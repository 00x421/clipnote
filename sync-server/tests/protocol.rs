// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end tests over a real loopback socket.
//!
//! Each test starts a server on a free port, connects fake devices with
//! `tokio-tungstenite`, and drives the protocol by hand — so what is asserted
//! is what a real client would see on the wire.

use std::net::SocketAddr;
use std::time::Duration;

use clipnote_server::{Config, Server};
use clipnote_sync_protocol::{
    ClientMessage, Command, CommandBody, DeviceInfo, ErrorCode, Meta, Op, OpBody, RejectReason,
    ResumeMode, ServerMessage, SyncEntry, PROTOCOL_VERSION, WS_PATH,
};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const KEY: &str = "test-key";

struct TestServer {
    addr: SocketAddr,
    server: Server,
}

impl TestServer {
    async fn start() -> Self {
        Self::start_with(|_| {}).await
    }

    async fn start_with(tweak: impl FnOnce(&mut Config)) -> Self {
        let dir = std::env::temp_dir().join(format!("clipnote-server-test-{}", uuid_like()));
        // Bind first, then serve the same listener: asking for port 0 and
        // reading it back off the bound socket is race-free, unlike binding a
        // probe socket, closing it, and hoping the port is still free.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut config = Config::new(dir, addr, KEY.to_string());
        // Tests must not wait 30 seconds for a keepalive.
        config.ping_interval = Duration::from_secs(3600);
        tweak(&mut config);
        let server = Server::open(config).unwrap();
        let serving = server.clone();
        tokio::spawn(async move {
            let _ = serving.serve(listener).await;
        });
        Self { addr, server }
    }

    fn url(&self) -> String {
        format!("ws://{}{}", self.addr, WS_PATH)
    }

    fn base(&self) -> String {
        format!("http://{}", self.addr)
    }
}

fn uuid_like() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    // The clock alone is not enough on Windows: parallel tests can start
    // within one clock tick and would then share a data directory.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}-{}", std::process::id(), nanos, NEXT.fetch_add(1, Ordering::Relaxed))
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn connect(url: &str, key: &str) -> Ws {
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {key}").parse().unwrap());
    let (ws, _) = tokio_tungstenite::connect_async(request)
        .await
        .expect("websocket upgrade");
    ws
}

async fn send(ws: &mut Ws, message: ClientMessage) {
    let text = clipnote_sync_protocol::to_json(&message).unwrap();
    ws.send(Message::Text(text.into())).await.unwrap();
}

async fn recv(ws: &mut Ws) -> ServerMessage {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("timed out waiting for the server")
            .expect("stream ended")
            .expect("frame error");
        match frame {
            Message::Text(text) => {
                return clipnote_sync_protocol::from_json(&text)
                    .expect("the server sent unparseable json")
            }
            Message::Ping(_) | Message::Pong(_) => continue,
            Message::Close(_) => panic!("the server closed the connection"),
            Message::Binary(_) | Message::Frame(_) => continue,
        }
    }
}

fn device(id: &str) -> DeviceInfo {
    DeviceInfo {
        id: id.into(),
        name: format!("host-{id}"),
        app_version: "test".into(),
    }
}

fn entry(hash: i64) -> SyncEntry {
    SyncEntry {
        content: format!("content {hash}"),
        content_type: "text".into(),
        content_hash: hash,
        source_app: "tests".into(),
        timestamp: 1_000,
        preview: "p".into(),
        is_pinned: false,
        use_count: 1,
        rich_content: String::new(),
        html_content: None,
        is_sensitive: false,
        link_title: String::new(),
        favicon_url: String::new(),
        tags: Vec::new(),
        blob_hash: None,
        blob_size: None,
    }
}

fn upsert(cid: i64, hash: i64) -> Command {
    Command {
        cid,
        cmd: CommandBody::Upsert { entry: entry(hash) },
    }
}

fn pin(cid: i64, hash: i64, pinned: bool) -> Command {
    Command {
        cid,
        cmd: CommandBody::SetPinned { hash, pinned },
    }
}

fn delete(cid: i64, hash: i64) -> Command {
    Command {
        cid,
        cmd: CommandBody::Delete { hash },
    }
}

/// Send `hello` and return the resume mode.
async fn hello(ws: &mut Ws, id: &str, cursor: Option<u64>) -> ResumeMode {
    send(
        ws,
        ClientMessage::Hello {
            v: PROTOCOL_VERSION,
            device: device(id),
            cursor,
            probe: false,
        },
    )
    .await;
    match recv(ws).await {
        ServerMessage::Welcome { mode, .. } => mode,
        other => panic!("expected welcome, got {other:?}"),
    }
}

/// Connect, say hello, and consume the initial snapshot.
async fn ready(server: &TestServer, id: &str) -> Ws {
    let mut ws = connect(&server.url(), KEY).await;
    assert_eq!(hello(&mut ws, id, None).await, ResumeMode::Snapshot);
    match recv(&mut ws).await {
        ServerMessage::Snapshot { done, .. } => assert!(done),
        other => panic!("expected a snapshot, got {other:?}"),
    }
    ws
}

/// Read until `want` matches, collecting the ops seen on the way.
async fn until<F: Fn(&ServerMessage) -> bool>(ws: &mut Ws, want: F) -> (ServerMessage, Vec<Op>) {
    let mut ops = Vec::new();
    loop {
        let message = recv(ws).await;
        // Ops are collected, but `want` still gets a chance to match them: a
        // caller waiting for `Ops` is a legitimate case.
        if let ServerMessage::Ops { ops: batch } = &message {
            ops.extend(batch.clone());
        }
        if want(&message) {
            return (message, ops);
        }
    }
}

async fn push(ws: &mut Ws, cmds: Vec<Command>) -> (Vec<clipnote_sync_protocol::CommandResult>, Vec<Op>) {
    send(ws, ClientMessage::Push { cmds }).await;
    let (message, ops) = until(ws, |m| matches!(m, ServerMessage::Pushed { .. })).await;
    match message {
        ServerMessage::Pushed { results } => (results, ops),
        other => panic!("expected pushed, got {other:?}"),
    }
}

#[tokio::test]
async fn a_missing_or_wrong_key_is_refused() {
    let server = TestServer::start().await;

    let err = tokio_tungstenite::connect_async(server.url())
        .await
        .expect_err("an unauthenticated upgrade must fail");
    assert!(format!("{err}").contains("401"), "{err}");

    let mut request = server.url().into_client_request().unwrap();
    request
        .headers_mut()
        .insert("authorization", "Bearer wrong".parse().unwrap());
    let err = tokio_tungstenite::connect_async(request)
        .await
        .expect_err("a wrong key must fail");
    assert!(format!("{err}").contains("401"), "{err}");

    let mut ws = connect(&server.url(), KEY).await;
    assert_eq!(hello(&mut ws, "dev-a", None).await, ResumeMode::Snapshot);
}

#[tokio::test]
async fn a_fresh_device_gets_one_empty_snapshot() {
    let server = TestServer::start().await;
    let mut ws = connect(&server.url(), KEY).await;
    assert_eq!(hello(&mut ws, "dev-a", None).await, ResumeMode::Snapshot);
    match recv(&mut ws).await {
        ServerMessage::Snapshot {
            seq,
            entries,
            meta,
            done,
        } => {
            assert_eq!(seq, 0);
            assert!(entries.is_empty());
            assert!(meta.is_empty());
            assert!(done);
        }
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

#[tokio::test]
async fn a_pushed_entry_reaches_the_sender_and_the_other_device() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    let mut b = ready(&server, "dev-b").await;

    let (results, ops) = push(&mut a, vec![upsert(1, 42)]).await;
    assert!(results[0].ok);
    assert_eq!(results[0].seq, Some(1));
    assert_eq!(ops.len(), 1, "the sender gets the change back too");

    let (message, ops) = until(&mut b, |m| matches!(m, ServerMessage::Ops { .. })).await;
    assert!(matches!(message, ServerMessage::Ops { .. }));
    assert_eq!(ops[0].seq, 1);
    match &ops[0].op {
        OpBody::Upsert { entry } => assert_eq!(entry.content_hash, 42),
        other => panic!("expected an upsert, got {other:?}"),
    }
}

#[tokio::test]
async fn reconnecting_with_a_cursor_replays_only_what_is_missing() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    push(&mut a, vec![upsert(1, 1)]).await;
    push(&mut a, vec![upsert(2, 2)]).await;

    let mut again = connect(&server.url(), KEY).await;
    assert_eq!(hello(&mut again, "dev-a", Some(1)).await, ResumeMode::Delta);
    let (_, ops) = until(&mut again, |m| {
        matches!(m, ServerMessage::Ops { ops } if ops.iter().any(|o| o.seq == 2))
    })
    .await;
    assert!(ops.iter().all(|o| o.seq > 1), "only ops after the cursor");
}

#[tokio::test]
async fn a_repeated_upsert_changes_nothing() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    push(&mut a, vec![upsert(1, 5)]).await;

    let (results, ops) = push(&mut a, vec![upsert(2, 5)]).await;
    assert!(ops.is_empty(), "no state change means no broadcast");
    assert!(results[0].ok);
    assert_eq!(results[0].seq, None);
}

#[tokio::test]
async fn a_pin_survives_an_upsert_and_rejects_after_a_delete() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    push(&mut a, vec![upsert(1, 9)]).await;
    push(&mut a, vec![pin(2, 9, true)]).await;

    let (_, ops) = push(&mut a, vec![upsert(3, 9)]).await;
    assert!(ops.is_empty(), "the same entry twice is not a change");

    push(&mut a, vec![delete(4, 9)]).await;
    let (results, ops) = push(&mut a, vec![pin(5, 9, true)]).await;
    assert!(ops.is_empty());
    assert_eq!(results[0].reason, Some(RejectReason::Deleted));

    let (results, ops) = push(&mut a, vec![upsert(6, 9)]).await;
    assert!(results[0].ok);
    assert_eq!(ops.len(), 1, "a copy after deletion is a new entry");
}

#[tokio::test]
async fn inventory_separates_missing_from_deleted() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    push(&mut a, vec![upsert(1, 1), upsert(2, 2)]).await;
    push(&mut a, vec![delete(3, 2)]).await;

    send(
        &mut a,
        ClientMessage::Inventory {
            hashes: vec![1, 2, 3],
        },
    )
    .await;
    match recv(&mut a).await {
        ServerMessage::Inventory { missing, deleted } => {
            assert_eq!(missing, vec![3]);
            assert_eq!(deleted, vec![2]);
        }
        other => panic!("expected inventory, got {other:?}"),
    }
}

#[tokio::test]
async fn meta_replaces_only_when_it_differs() {
    let server = TestServer::start().await;
    let mut a = ready(&server, "dev-a").await;
    let meta = Meta::settings(
        [("theme".to_string(), "dark".to_string())]
            .into_iter()
            .collect(),
    );
    let command = |cid: i64, meta: Meta| Command {
        cid,
        cmd: CommandBody::Meta { meta },
    };

    let (_, ops) = push(&mut a, vec![command(1, meta.clone())]).await;
    assert_eq!(ops.len(), 1);
    let (results, ops) = push(&mut a, vec![command(2, meta)]).await;
    assert!(results[0].ok);
    assert!(ops.is_empty());
}

#[tokio::test]
async fn a_second_connection_with_the_same_id_supersedes_the_first() {
    let server = TestServer::start().await;
    let mut first = ready(&server, "dev-a").await;
    let mut second = connect(&server.url(), KEY).await;
    hello(&mut second, "dev-a", None).await;

    // Keepalives (including the ones the tests turn off) and any queued ops may
    // arrive first; what matters is that the notice eventually does.
    let (message, _) = until(&mut first, |m| matches!(m, ServerMessage::Error { .. })).await;
    match message {
        ServerMessage::Error { code, fatal, .. } => {
            assert_eq!(code, ErrorCode::Superseded);
            assert!(fatal);
        }
        other => panic!("expected a superseded error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_protocol_version_mismatch_is_fatal() {
    let server = TestServer::start().await;
    let mut ws = connect(&server.url(), KEY).await;
    send(
        &mut ws,
        ClientMessage::Hello {
            v: PROTOCOL_VERSION + 1,
            device: device("dev-a"),
            cursor: None,
            probe: false,
        },
    )
    .await;
    match recv(&mut ws).await {
        ServerMessage::Error { code, fatal, .. } => {
            assert_eq!(code, ErrorCode::Version);
            assert!(fatal);
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_probe_is_answered_but_never_recorded_as_a_device() {
    let server = TestServer::start().await;

    // The settings screen's "test" button: it has to see a welcome, so the address
    // and key are proven, but it must leave no trace.
    let mut probe = connect(&server.url(), KEY).await;
    send(
        &mut probe,
        ClientMessage::Hello {
            v: PROTOCOL_VERSION,
            device: device("probe-only"),
            cursor: None,
            probe: true,
        },
    )
    .await;
    match recv(&mut probe).await {
        ServerMessage::Welcome { devices, mode, .. } => {
            assert_eq!(mode, ResumeMode::Snapshot);
            assert!(
                devices.iter().all(|d| d.id != "probe-only"),
                "a probe must not appear in its own device list"
            );
        }
        other => panic!("expected welcome, got {other:?}"),
    }

    // A real device connecting afterwards must not see the probe either.
    let mut ws = connect(&server.url(), KEY).await;
    send(
        &mut ws,
        ClientMessage::Hello {
            v: PROTOCOL_VERSION,
            device: device("dev-a"),
            cursor: None,
            probe: false,
        },
    )
    .await;
    match recv(&mut ws).await {
        ServerMessage::Welcome { devices, .. } => {
            assert!(
                devices.iter().all(|d| d.id != "probe-only"),
                "a probe must never be recorded: {devices:?}"
            );
            assert!(
                devices.iter().any(|d| d.id == "dev-a"),
                "a real connection is recorded: {devices:?}"
            );
        }
        other => panic!("expected welcome, got {other:?}"),
    }
}

#[tokio::test]
async fn a_cursor_behind_the_compacted_log_gets_a_snapshot() {
    let server = TestServer::start_with(|config| {
        config.log_retention = Duration::from_millis(0);
    })
    .await;
    let mut a = ready(&server, "dev-a").await;
    push(&mut a, vec![upsert(1, 1)]).await;
    push(&mut a, vec![upsert(2, 2)]).await;

    tokio::time::sleep(Duration::from_millis(20)).await;
    server.server.compact_once().await.unwrap();

    let mut stale = connect(&server.url(), KEY).await;
    assert_eq!(
        hello(&mut stale, "dev-b", Some(0)).await,
        ResumeMode::Snapshot
    );
}

#[tokio::test]
async fn an_oversized_entry_is_rejected() {
    let server = TestServer::start_with(|config| {
        config.limits.max_entry_bytes = 200;
    })
    .await;
    let mut a = ready(&server, "dev-a").await;

    let mut big = entry(1);
    big.content = "x".repeat(1_000);
    let (results, ops) = push(
        &mut a,
        vec![Command {
            cid: 1,
            cmd: CommandBody::Upsert { entry: big },
        }],
    )
    .await;
    assert!(ops.is_empty());
    assert!(!results[0].ok);
    assert_eq!(results[0].reason, Some(RejectReason::TooLarge));
}

#[tokio::test]
async fn data_blocks_round_trip_and_bad_names_are_not_found() {
    let server = TestServer::start_with(|config| {
        config.limits.max_blob_bytes = 8;
    })
    .await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let auth = format!("Bearer {KEY}");

    let put = client
        .put(format!("{}/v1/blobs/42", server.base()))
        .header("authorization", &auth)
        .body("hello")
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), 204);

    let head = client
        .head(format!("{}/v1/blobs/42", server.base()))
        .header("authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(head.status(), 200);

    let get = client
        .get(format!("{}/v1/blobs/42", server.base()))
        .header("authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(get.status(), 200);
    assert_eq!(get.text().await.unwrap(), "hello");

    // Content-addressed, so writing it again is not an error.
    let again = client
        .put(format!("{}/v1/blobs/42", server.base()))
        .header("authorization", &auth)
        .body("hello")
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 204);

    let big = client
        .put(format!("{}/v1/blobs/43", server.base()))
        .header("authorization", &auth)
        .body("0123456789")
        .send()
        .await
        .unwrap();
    assert_eq!(big.status(), 413);

    let bad = client
        .get(format!("{}/v1/blobs/..%2Fescape", server.base()))
        .header("authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 404);

    let unauthorised = client
        .get(format!("{}/v1/blobs/42", server.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(unauthorised.status(), 401);

    let health = client
        .get(format!("{}/healthz", server.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), 200);
}

/// The ping the server sends is the protocol's text `Ping`, and the answer is
/// the protocol's text `Pong`. Both sides went through the same code path as a
/// WebSocket control frame once, and the two were confused: an answered probe
/// has to keep this very socket alive across many intervals.
#[tokio::test]
async fn a_device_that_answers_pings_keeps_one_connection() {
    let server = TestServer::start_with(|c| {
        c.ping_interval = Duration::from_millis(60);
        c.pong_timeout = Duration::from_millis(40);
    })
    .await;
    let mut ws = ready(&server, "dev-a").await;

    for _ in 0..8 {
        match recv(&mut ws).await {
            ServerMessage::Ping => send(&mut ws, ClientMessage::Pong).await,
            other => panic!("expected a ping, got {other:?}"),
        }
    }

    // The same socket still works: no reconnect happened.
    send(&mut ws, ClientMessage::Push { cmds: vec![upsert(1, 4242)] }).await;
    loop {
        match recv(&mut ws).await {
            ServerMessage::Ping => send(&mut ws, ClientMessage::Pong).await,
            ServerMessage::Pushed { results } => {
                assert!(results[0].ok);
                break;
            }
            ServerMessage::Ops { .. } => {}
            other => panic!("unexpected message on a live connection: {other:?}"),
        }
    }
}

/// A device that has gone silent (a half-open socket delivers nothing at all)
/// is given up on when the probe's timeout expires — not sooner, and not
/// renewed forever on every interval.
#[tokio::test]
async fn one_unanswered_probe_ends_the_session_when_its_timeout_expires() {
    let server = TestServer::start_with(|c| {
        c.ping_interval = Duration::from_millis(40);
        c.pong_timeout = Duration::from_millis(300);
    })
    .await;
    let mut ws = ready(&server, "dev-a").await;

    let opened = std::time::Instant::now();
    let mut pings = 0;
    loop {
        match tokio::time::timeout(Duration::from_millis(1500), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                match clipnote_sync_protocol::from_json::<ServerMessage>(&text).unwrap() {
                    ServerMessage::Ping => pings += 1,
                    other => panic!("unexpected message: {other:?}"),
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => break,
            Ok(Some(Ok(_))) => continue,
            Err(_) => panic!("the server kept a silent connection open past its timeout"),
        }
    }
    assert_eq!(pings, 1, "an unanswered probe must not be renewed every interval");
    assert!(
        opened.elapsed() >= Duration::from_millis(300),
        "the connection was closed before the pong timeout expired"
    );
}
