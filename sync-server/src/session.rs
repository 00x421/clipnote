//! The session: one WebSocket, from `hello` to close.
//!
//! The ordering rule that makes the whole thing correct lives here. The
//! initial stream (resume ops, or a snapshot) is read from the database and
//! written to the socket *before* the live channel is drained, and the
//! connection was registered with the hub before that read. Anything committed
//! after the read therefore has a `seq` beyond what the stream covered and
//! waits in the channel, so the device sees a gap-free, duplicate-free
//! sequence.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use clipnote_sync_protocol::{
    ClientMessage, ErrorCode, ResumeMode, ServerMessage, PROTOCOL_VERSION,
};
use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use tokio::sync::mpsc;

use crate::db;
use crate::hub::Hub;
use crate::server::Server;

pub struct SessionContext {
    pub server: Server,
    pub hub: Arc<Hub>,
}

/// Drive one connection until it closes.
pub async fn run(mut socket: WebSocket, ctx: SessionContext) {
    let cfg = ctx.server.config().clone();

    // 1. Handshake.
    let hello = match tokio::time::timeout(Duration::from_secs(10), socket.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => match clipnote_sync_protocol::from_json::<ClientMessage>(&text) {
            Ok(ClientMessage::Hello { v, device, cursor, probe }) => Some((v, device, cursor, probe)),
            _ => None,
        },
        _ => None,
    };
    let Some((v, device, cursor, probe)) = hello else {
        let _ = send(&mut socket, &ServerMessage::Error {
            code: ErrorCode::BadMessage,
            message: "expected a hello message first".into(),
            fatal: true,
        })
        .await;
        let _ = socket.close().await;
        return;
    };

    if v != PROTOCOL_VERSION {
        let _ = send(&mut socket, &ServerMessage::Error {
            code: ErrorCode::Version,
            message: format!("server speaks protocol {PROTOCOL_VERSION}, device sent {v}"),
            fatal: true,
        })
        .await;
        let _ = socket.close().await;
        return;
    }

    // A probe (the settings screen's "test" button) only has to prove the address
    // and the key: answering the handshake and closing is the whole contract. It
    // must not be recorded as a device — it would sit in every device list forever
    // — and must not be registered with the hub, which would supersede the real
    // connection this machine already has.
    if probe {
        let db = ctx.server.db();
        let server_id = db
            .call(|conn| db::ensure_server_id(conn))
            .await
            .unwrap_or_default();
        let _ = send(
            &mut socket,
            &ServerMessage::Welcome {
                v: PROTOCOL_VERSION,
                server_version: ctx.server.version().to_string(),
                server_id,
                // Nothing follows a probe: the client closes once it reads this.
                mode: ResumeMode::Snapshot,
                limits: ctx.server.config().limits,
                devices: Vec::new(),
            },
        )
        .await;
        let _ = socket.close().await;
        return;
    }

    let device_id = device.id.clone();
    let db = ctx.server.db();

    // 2. Register before reading anything, so no change committed during the
    //    initial stream can slip between the two.
    let (token, mut live_rx, previous) = ctx.hub.register(&device_id);
    if let Some(previous) = previous {
        warn!("device {device_id} reconnected; closing the older connection");
        ctx.hub.supersede(previous);
    }

    let outcome = handshake_and_stream(&ctx, &mut socket, &device, cursor).await;

    // 3. Live loop.
    if outcome.is_ok() && !outcome.unwrap_or(false) {
        let reason = live_loop(&ctx, &mut socket, &mut live_rx, &device_id, &cfg.ping_interval, &cfg.pong_timeout).await;
        if let Err(e) = reason {
            debug!("session for {device_id} ended: {e}");
        }
    }

    ctx.hub.unregister(&device_id, token);
    let closing_id = device_id.clone();
    let _ = db
        .call(move |conn| {
            db::touch_device(conn, &closing_id)?;
            Ok(())
        })
        .await;
    let _ = socket.close().await;
}

/// Returns `Ok(true)` when the session should stop after the initial stream
/// (a fatal error was sent), `Ok(false)` when it should continue live.
async fn handshake_and_stream(
    ctx: &SessionContext,
    socket: &mut WebSocket,
    device: &clipnote_sync_protocol::DeviceInfo,
    cursor: Option<u64>,
) -> Result<bool, String> {
    let db = ctx.server.db();
    let hub = ctx.hub.clone();
    let limits = ctx.server.config().limits;
    let server_version = ctx.server.version().to_string();
    let device_id = device.id.clone();
    let own = device.clone();

    // Everything the welcome needs, plus the decision, in one database turn.
    let prepared = db
        .call(move |conn| {
            db::upsert_device(conn, &own)?;
            let server_id = db::ensure_server_id(conn)?;
            let head = db::head_seq(conn)?;
            let resumable = match cursor {
                None => false,
                Some(c) => db::cursor_is_resumable(conn, c)?,
            };
            let devices = db::list_devices(conn, &|id: &str| id == device_id || hub.is_online(id))?;
            Ok((server_id, head, resumable, devices))
        })
        .await?;
    let (server_id, head, resumable, devices) = prepared;

    let mode = if resumable { ResumeMode::Delta } else { ResumeMode::Snapshot };
    send(
        socket,
        &ServerMessage::Welcome {
            v: PROTOCOL_VERSION,
            server_version,
            server_id,
            mode,
            limits,
            devices,
        },
    )
    .await?;

    if let (ResumeMode::Delta, Some(from)) = (mode, cursor) {
        // Page the log until the device is caught up to `head`. Anything newer
        // is already queued on the live channel by then.
        let mut after = from;
        while after < head {
            let batch = db
                .call(move |conn| db::ops_after(conn, after, limits.max_items))
                .await?;
            if batch.is_empty() {
                break;
            }
            let last = batch[batch.len() - 1].seq;
            send(socket, &ServerMessage::Ops { ops: batch }).await?;
            after = last;
        }
        info!("device {} resumed from {from} to {after}", device.id);
        return Ok(false);
    }

    // Snapshot: send every live entry, then the meta sections, then `done`.
    // `seq` is the head the snapshot reflects; the device continues from there.
    let (entries, meta) = db
        .call(|conn| Ok((db::alive_entries(conn)?, db::all_meta(conn)?)))
        .await?;
    let entry_chunks: Vec<Vec<_>> = if entries.is_empty() {
        vec![Vec::new()]
    } else {
        entries.chunks(limits.max_items.max(1)).map(|c| c.to_vec()).collect()
    };
    let last_index = entry_chunks.len() - 1;
    for (i, chunk) in entry_chunks.into_iter().enumerate() {
        let is_last = i == last_index;
        send(
            socket,
            &ServerMessage::Snapshot {
                seq: head,
                entries: chunk,
                meta: if is_last { meta.clone() } else { Vec::new() },
                done: is_last,
            },
        )
        .await?;
    }
    info!("device {} took a snapshot at seq {head}", device.id);
    Ok(false)
}

/// Pump both directions until either side ends the conversation.
async fn live_loop(
    ctx: &SessionContext,
    socket: &mut WebSocket,
    live_rx: &mut mpsc::Receiver<ServerMessage>,
    device_id: &str,
    ping_interval: &Duration,
    pong_timeout: &Duration,
) -> Result<(), String> {
    let mut ping = tokio::time::interval(*ping_interval);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut awaiting_pong: Option<tokio::time::Instant> = None;

    loop {
        tokio::select! {
            from_hub = live_rx.recv() => {
                match from_hub {
                    Some(message) => {
                        if send(socket, &message).await.is_err() {
                            return Ok(());
                        }
                    }
                    None => return Ok(()),
                }
            }

            incoming = socket.next() => {
                let Some(frame) = incoming else { return Ok(()) };
                let frame = frame.map_err(|e| e.to_string())?;
                match frame {
                    Message::Text(text) => {
                        let message: ClientMessage = match clipnote_sync_protocol::from_json(&text) {
                            Ok(m) => m,
                            Err(e) => {
                                warn!("device {device_id} sent a message that cannot be parsed: {e}");
                                send(socket, &ServerMessage::Error {
                                    code: ErrorCode::BadMessage,
                                    message: "message could not be parsed".into(),
                                    fatal: false,
                                }).await?;
                                continue;
                            }
                        };
                        if handle_client_message(ctx, socket, device_id, message).await? {
                            return Ok(());
                        }
                    }
                    Message::Pong(_) | Message::Ping(_) => {
                        awaiting_pong = None;
                    }
                    Message::Close(_) => return Ok(()),
                    Message::Binary(_) => {}
                }
            }

            _ = ping.tick() => {
                if let Some(since) = awaiting_pong {
                    if since.elapsed() >= *pong_timeout {
                        debug!("device {device_id} stopped answering pings");
                        return Ok(());
                    }
                }
                send(socket, &ServerMessage::Ping).await?;
                awaiting_pong = Some(tokio::time::Instant::now());
            }
        }
    }
}

/// Returns true when the session must stop.
async fn handle_client_message(
    ctx: &SessionContext,
    socket: &mut WebSocket,
    device_id: &str,
    message: ClientMessage,
) -> Result<bool, String> {
    let cfg = ctx.server.config().clone();
    match message {
        ClientMessage::Push { cmds } => {
            if cmds.len() > cfg.limits.max_items {
                send(socket, &ServerMessage::Error {
                    code: ErrorCode::BadMessage,
                    message: format!("at most {} commands per message", cfg.limits.max_items),
                    fatal: false,
                })
                .await?;
                return Ok(false);
            }
            let db = ctx.server.db();
            let hub = ctx.hub.clone();
            let limits = cfg.limits;
            let id = device_id.to_string();
            // One database turn produces the results and the ops together, so
            // the broadcast below cannot miss or reorder anything.
            let (results, ops) = db
                .call(move |conn| {
                    db::apply_push(conn, &id, &cmds, limits.max_entry_bytes, limits.max_items)
                })
                .await?;
            // The sender learns its changes took effect before the reply: send
            // its own ops on its socket first, broadcast to everyone else
            // second. Two devices therefore always see the same per-connection
            // order, and a client never has to reason about a race between
            // `Ops` and `Pushed`.
            for group in ops.chunks(limits.max_items.max(1)) {
                send(socket, &ServerMessage::Ops { ops: group.to_vec() }).await?;
            }
            hub.broadcast_except(Some(device_id), &ops, limits);
            send(socket, &ServerMessage::Pushed { results }).await?;
        }

        ClientMessage::Ack { seq } => {
            let db = ctx.server.db();
            let id = device_id.to_string();
            db.call(move |conn| db::set_device_cursor(conn, &id, seq)).await?;
        }

        ClientMessage::Inventory { hashes } => {
            if hashes.len() > 5000 {
                send(socket, &ServerMessage::Error {
                    code: ErrorCode::BadMessage,
                    message: "at most 5000 hashes per inventory".into(),
                    fatal: false,
                })
                .await?;
                return Ok(false);
            }
            let db = ctx.server.db();
            let (missing, deleted) = db
                .call(move |conn| db::inventory(conn, &hashes))
                .await?;
            send(socket, &ServerMessage::Inventory { missing, deleted }).await?;
        }

        ClientMessage::Pong => {}

        ClientMessage::Hello { .. } => {
            send(socket, &ServerMessage::Error {
                code: ErrorCode::BadMessage,
                message: "hello is only accepted once".into(),
                fatal: true,
            })
            .await?;
            return Ok(true);
        }
    }
    Ok(false)
}

async fn send(socket: &mut WebSocket, message: &ServerMessage) -> Result<(), String> {
    let text = clipnote_sync_protocol::to_json(message).map_err(|e| e.to_string())?;
    socket
        .send(Message::Text(text.into()))
        .await
        .map_err(|e| e.to_string())
}
