// SPDX-License-Identifier: GPL-3.0-or-later
//! The socket loop: hello, resume, push, apply, reconnect.
//!
//! One connection is one [`Session`]. Everything remembered between messages
//! lives there: the cursor, the limits the server reported, the batch currently
//! in flight. The loop only decides *when* to act — a message arrived, or the
//! 200 ms tick fired and the outbox can be drained.
//!
//! The three ordering rules that make two devices converge:
//!
//! * One push at a time. The outbox rows are deleted when the server answers
//!   `pushed`, so a slow batch cannot be doubled up by the next tick, and a
//!   dropped connection simply leaves the rows queued.
//! * A batch is built from the entries' *current* state and acknowledged by
//!   `(hash, ver)`. A local change made while the batch was in flight bumps
//!   `ver`, so that change survives and is sent again.
//! * Anything received is applied inside a transaction that raises
//!   `apply_depth`, so the outbox triggers stay silent and nothing echoes back.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use clipnote_sync_protocol::{
    blob_path, ClientMessage, CommandBody, DeviceStatus, ErrorCode, Limits, Op, OpBody, ResumeMode,
    ServerMessage,
};
use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use rusqlite::params;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;

use crate::AppState;

use super::{apply, outbox, OtherDevice};

/// How often the loop looks at the outbox. Small enough that a copy shows up on
/// the other machine almost immediately, large enough to stay free when idle.
const TICK: Duration = Duration::from_millis(200);

/// A flush that could not send everything waits this long before trying again,
/// so a failing image upload cannot turn into 5 requests per second.
const RETRY_MIN: Duration = Duration::from_secs(2);
const RETRY_MAX: Duration = Duration::from_secs(60);

/// What the settings screen shows between messages. Written by the loop, read by
/// `status()`; a plain string rather than an enum so the frontend can render a
/// state it does not know yet.
static STATE: Mutex<String> = Mutex::new(String::new());

/// The other devices the last `welcome` reported.
static DEVICES: Mutex<Vec<OtherDevice>> = Mutex::new(Vec::new());

fn set_state(value: &str) {
    if let Ok(mut slot) = STATE.lock() {
        *slot = value.to_string();
    }
}

/// `unconfigured`, `connecting`, `connected`, `retrying` or `idle`.
pub fn current_state() -> String {
    STATE
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| "idle".into())
}

/// The peers from the last handshake, minus this device.
pub fn known_devices() -> Vec<OtherDevice> {
    DEVICES.lock().map(|d| d.clone()).unwrap_or_default()
}

fn set_devices(list: &[DeviceStatus], own_id: &str) {
    let others: Vec<OtherDevice> = list
        .iter()
        .filter(|device| device.id != own_id)
        .map(|device| OtherDevice {
            name: device.name.clone(),
            online: device.online,
            last_seen_at: device.last_seen_at,
        })
        .collect();
    if let Ok(mut slot) = DEVICES.lock() {
        *slot = others;
    }
}

/// `(pending, last_sync_ts, server_id, cursor)` for the status card. Never
/// touches the network, so the settings screen can poll it freely.
pub fn read_progress(state: &AppState) -> (i64, i64, String, Option<u64>) {
    let Ok(conn) = state.db.lock() else {
        return (0, 0, String::new(), None);
    };
    let pending = outbox::pending_count(&conn);
    let row: rusqlite::Result<(i64, String, Option<i64>)> = conn.query_row(
        "SELECT last_sync_ts, server_id, applied_seq FROM sync_live_state WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    );
    match row {
        Ok((last_sync, server_id, cursor)) => (
            pending,
            last_sync,
            server_id,
            cursor.and_then(|v| u64::try_from(v).ok()),
        ),
        Err(_) => (pending, 0, String::new(), None),
    }
}

/// Which server the stored cursor belongs to, and how far it reaches.
fn read_cursor(state: &AppState) -> (String, Option<u64>) {
    let (_, _, server_id, cursor) = read_progress(state);
    (server_id, cursor)
}

/// Record which server a cursor belongs to. Passing `None` clears the position
/// too, which is what a changed `server_id` requires: the numbers refer to a
/// history this device has never seen and mean nothing here.
fn store_server(state: &AppState, server_id: &str, cursor: Option<u64>) {
    let Ok(conn) = state.db.lock() else { return };
    let _ = conn.execute(
        "UPDATE sync_live_state SET server_id = ?1, applied_seq = ?2 WHERE id = 1",
        params![server_id, cursor.map(|c| c as i64)],
    );
}

fn data_dir(state: &AppState) -> Result<PathBuf, String> {
    let guard = state.data_dir.lock().map_err(|e| e.to_string())?;
    Ok(guard.clone())
}

fn notify_history_changed(app: &tauri::AppHandle) {
    use tauri::Emitter;
    // Remote changes landed. The frontend refetches; it deliberately does not
    // play a sound or steal focus, because the user did not copy anything.
    let _ = app.emit("history-changed", ());
}

/// Only the ops beyond the cursor are worth applying. Kept separate so it can be
/// tested without a socket: a replayed op must never move the cursor backwards.
fn ops_after(ops: Vec<Op>, cursor: Option<u64>) -> Vec<Op> {
    ops.into_iter()
        .filter(|op| Some(op.seq) > cursor)
        .collect()
}

// ── Loop ────────────────────────────────────────────────────────────────────

/// Run until the generation is retired: connect, sync, back off, repeat.
pub async fn run_until_stopped(generation: u64, app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;

    let mut backoff = Duration::from_secs(1);
    loop {
        if !super::still_current(generation) {
            set_state("idle");
            return Ok(());
        }

        let config = {
            let state = app.state::<AppState>();
            match super::live_config(&state) {
                Ok(config) => config,
                Err(e) => {
                    // Nothing to connect to. Stop instead of retrying forever.
                    super::record_error(e);
                    set_state("idle");
                    return Ok(());
                }
            }
        };

        set_state("connecting");
        let outcome = run_session(generation, &app, &config).await;

        if !super::still_current(generation) {
            set_state("idle");
            return Ok(());
        }

        match outcome {
            Ok(()) => {
                info!("[live-sync] connection closed");
                backoff = Duration::from_secs(1);
            }
            Err(e) => {
                warn!("[live-sync] {e}");
                super::record_error(e);
            }
        }

        set_state("retrying");
        wait_or_stop(generation, backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(60));
    }
}

/// Sleep in slices so a disconnect is honoured immediately instead of waiting
/// out an exponential backoff.
async fn wait_or_stop(generation: u64, total: Duration) {
    let slice = Duration::from_millis(250);
    let mut waited = Duration::ZERO;
    while waited < total {
        if !super::still_current(generation) {
            return;
        }
        tokio::time::sleep(slice).await;
        waited += slice;
    }
}

/// What the select produced.
enum Action {
    Text(String),
    Tick,
}

/// One connection, from `hello` to close. `Ok(())` means it ended and a
/// reconnect is worthwhile; `Err` carries the reason for the status card.
async fn run_session(
    generation: u64,
    app: &tauri::AppHandle,
    config: &super::LiveConfig,
) -> Result<(), String> {
    use tauri::Manager;

    let request = super::build_request(&config.ws_url()?, &config.key)?;
    let (socket, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| format!("连接失败: {e}"))?;
    let (mut sink, mut stream) = socket.split();

    let (server_id, cursor) = {
        let state = app.state::<AppState>();
        read_cursor(&state)
    };
    let temp_dir = {
        let state = app.state::<AppState>();
        data_dir(&state)?.join("live-blobs")
    };

    let mut session = Session {
        app,
        config,
        server_id,
        cursor,
        limits: Limits::default(),
        next_cid: 1,
        pending: None,
        push_after: Instant::now(),
        push_backoff: RETRY_MIN,
        http: super::client()?,
        http_base: config.http_base()?,
        temp_dir,
    };

    super::send_message(
        &mut sink,
        &ClientMessage::Hello {
            v: super::protocol_version(),
            device: config.device.clone(),
            cursor: session.cursor,
            // A real connection: this device must be recorded and registered.
            probe: false,
        },
    )
    .await?;

    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        if !super::still_current(generation) {
            let _ = sink.close().await;
            return Ok(());
        }

        let action = tokio::select! {
            frame = stream.next() => match frame {
                None => return Ok(()),
                Some(Err(e)) => return Err(format!("连接中断: {e}")),
                Some(Ok(Message::Text(text))) => Some(Action::Text(text.to_string())),
                Some(Ok(Message::Close(_))) => return Ok(()),
                // Ping/Pong frames are answered by the WebSocket layer itself.
                Some(Ok(_)) => None,
            },
            _ = tick.tick() => Some(Action::Tick),
        };

        match action {
            None => {}
            Some(Action::Tick) => session.flush(&mut sink).await?,
            Some(Action::Text(text)) => {
                let message: ServerMessage = match clipnote_sync_protocol::from_json(&text) {
                    Ok(message) => message,
                    Err(e) => {
                        warn!("[live-sync] ignoring a message that cannot be parsed: {e}");
                        continue;
                    }
                };
                if session.handle(&mut sink, message).await? == Flow::Stop {
                    let _ = sink.close().await;
                    return Ok(());
                }
            }
        }
    }
}

#[derive(PartialEq, Eq)]
enum Flow {
    Continue,
    Stop,
}

// ── One connection's state ──────────────────────────────────────────────────

/// A batch that has been sent and is waiting for `pushed`.
struct InFlight {
    /// `(cid, (hash, ver))` for every command in the batch, in order.
    sent: Vec<(i64, (i64, i64))>,
    /// Rows that could not be turned into a command at all.
    dropped: Vec<(i64, i64)>,
}

struct Session<'a> {
    app: &'a tauri::AppHandle,
    config: &'a super::LiveConfig,
    server_id: String,
    cursor: Option<u64>,
    limits: Limits,
    next_cid: i64,
    pending: Option<InFlight>,
    /// Earliest instant the next flush may try again after a failed one.
    push_after: Instant,
    push_backoff: Duration,
    http: reqwest::Client,
    http_base: String,
    temp_dir: PathBuf,
}

impl<'a> Session<'a> {
    /// Borrowing the `AppHandle` out of `self` first keeps the returned guard
    /// independent of `&self`, so the rest of a method can still mutate.
    fn state(&self) -> tauri::State<'a, AppState> {
        use tauri::Manager;
        self.app.state::<AppState>()
    }

    async fn handle<S>(&mut self, sink: &mut S, message: ServerMessage) -> Result<Flow, String>
    where
        S: futures_util::Sink<Message> + Unpin,
        S::Error: std::fmt::Display,
    {
        match message {
            ServerMessage::Welcome {
                v,
                server_version,
                server_id,
                mode,
                limits,
                devices,
            } => {
                if v != super::protocol_version() {
                    return Err(format!(
                        "服务器协议版本 {v} 与本机 {} 不一致",
                        super::protocol_version()
                    ));
                }
                self.limits = limits;
                set_devices(&devices, &self.config.device.id);
                super::clear_error();

                // A different `server_id` means the numbers refer to a history
                // this device has never seen. Drop the cursor before anything is
                // applied; if the server assumed a resume, reconnect once more
                // so it sends a snapshot instead.
                let changed = !self.server_id.is_empty() && self.server_id != server_id;
                self.server_id = server_id.clone();
                if changed {
                    warn!("[live-sync] the server identity changed; discarding the local cursor");
                    self.cursor = None;
                }
                let cursor = self.cursor;
                store_server(&self.state(), &server_id, cursor);

                info!(
                    "[live-sync] connected to {server_version} ({server_id}), {mode:?} from {cursor:?}"
                );
                set_state("connected");
                if changed && mode == ResumeMode::Delta {
                    return Ok(Flow::Stop);
                }

                // Tell the server what this device already has, on every
                // connection. The outbox triggers only cover writes made while
                // this device was running, so entries kept while it was offline
                // — or from before it ever synced — are unknown to the server;
                // they never enter the outbox by themselves. The server answers
                // with the hashes it has never seen (we queue them) and the ones
                // it has deleted (we drop them), which is also how deletions made
                // while we were offline reach us. Sending it only after a
                // snapshot would leave every `delta` resume without it.
                let inventory = {
                    let state = self.state();
                    apply::local_inventory(&state, 5000)?
                };
                super::send_message(sink, &ClientMessage::Inventory { hashes: inventory }).await?;
                Ok(Flow::Continue)
            }

            ServerMessage::Snapshot {
                seq,
                entries,
                meta,
                done,
            } => {
                self.apply_snapshot(seq, entries, meta, done).await?;
                Ok(Flow::Continue)
            }

            ServerMessage::Ops { ops } => {
                self.apply_ops(sink, ops).await?;
                Ok(Flow::Continue)
            }

            ServerMessage::Pushed { results } => {
                self.finish_push(results)?;
                Ok(Flow::Continue)
            }

            ServerMessage::Inventory { missing, deleted } => {
                let state = self.state();
                if let Err(e) = apply::remove_deleted(&state, &deleted) {
                    warn!("[live-sync] dropping deleted entries failed: {e}");
                }
                let queued = apply::queue_missing(&state, &missing)?;
                if queued > 0 {
                    info!("[live-sync] inventory: {queued} local entries queued for upload");
                }
                drop(state);
                if queued > 0 || !deleted.is_empty() {
                    notify_history_changed(self.app);
                }
                Ok(Flow::Continue)
            }

            ServerMessage::Ping => {
                super::send_message(sink, &ClientMessage::Pong).await?;
                Ok(Flow::Continue)
            }

            ServerMessage::Error {
                code,
                message,
                fatal,
            } => {
                let text = format!("服务器错误: {message}");
                if fatal {
                    return Err(text);
                }
                // A non-fatal error concerns one message (an oversized or
                // unparseable batch, usually). Keep the connection, and forget
                // the batch in flight so the next tick rebuilds it instead of
                // waiting for a `pushed` that will never come.
                warn!("[live-sync] non-fatal server error ({code:?}): {message}");
                if code == ErrorCode::BadMessage {
                    self.pending = None;
                }
                super::record_error(text);
                Ok(Flow::Continue)
            }
        }
    }

    /// Send the queued changes, if there is anything to send and nothing is in
    /// flight already.
    async fn flush<S>(&mut self, sink: &mut S) -> Result<(), String>
    where
        S: futures_util::Sink<Message> + Unpin,
        S::Error: std::fmt::Display,
    {
        if self.pending.is_some() || Instant::now() < self.push_after {
            return Ok(());
        }

        let batch = {
            let state = self.state();
            outbox::build_batch(&state, self.limits.max_items.max(1), self.next_cid)?
        };

        if batch.commands.is_empty() {
            if !batch.dropped.is_empty() {
                // Only rows that could not be translated at all (the entry is
                // gone, or it turned out to be sensitive). Drop them, or the
                // queue would retry them on every tick forever.
                let state = self.state();
                outbox::ack(&state, &[], &batch.dropped)?;
            }
            return Ok(());
        }

        // Images travel as separate HTTP uploads before the entry that points at
        // them. An entry whose upload failed stays queued (its row is not
        // acknowledged), because a peer cannot render it without the data block.
        let mut failed: HashSet<i64> = HashSet::new();
        for (hash, bytes) in &batch.blobs {
            if let Err(e) = self.upload_blob(*hash, bytes).await {
                warn!("[live-sync] uploading image {hash} failed: {e}");
                failed.insert(*hash);
            }
        }

        // The batch's cids were handed out consecutively by `build_batch`, so the
        // next batch must start above the highest one used — not above the number
        // of commands we actually sent, which is smaller when an upload failed.
        let highest_cid = batch.commands.iter().map(|c| c.cid).max();

        let mut commands = Vec::new();
        let mut sent: Vec<(i64, (i64, i64))> = Vec::new();
        for (index, command) in batch.commands.into_iter().enumerate() {
            if let CommandBody::Upsert { entry } = &command.cmd {
                if failed.contains(&entry.content_hash) {
                    continue;
                }
            }
            // `build_batch` emits exactly one acknowledgement per command, in the
            // same order, so the index is the join key.
            let Some(ack) = batch.acked.get(index).copied() else {
                break;
            };
            sent.push((command.cid, ack));
            commands.push(command);
        }

        if commands.is_empty() {
            // Every entry in the batch was an image whose upload failed. The rows
            // stay queued; wait before trying again rather than spinning on the
            // same tick. Untranslatable rows still go, or they would never clear.
            if !batch.dropped.is_empty() {
                let state = self.state();
                outbox::ack(&state, &[], &batch.dropped)?;
            }
            self.push_after = Instant::now() + self.push_backoff;
            self.push_backoff = (self.push_backoff * 2).min(RETRY_MAX);
            return Ok(());
        }

        debug!("[live-sync] pushing {} command(s)", commands.len());
        super::send_message(sink, &ClientMessage::Push { cmds: commands }).await?;
        if let Some(highest) = highest_cid {
            self.next_cid = highest + 1;
        }
        self.push_backoff = RETRY_MIN;
        self.pending = Some(InFlight {
            sent,
            dropped: batch.dropped,
        });
        Ok(())
    }

    async fn upload_blob(&self, hash: i64, bytes: &[u8]) -> Result<(), String> {
        let url = format!("{}{}", self.http_base, blob_path(hash));
        let response = self
            .http
            .put(&url)
            .bearer_auth(&self.config.key)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!("HTTP {}", response.status()))
        }
    }

    /// The server answered the batch in flight, so the queue rows it represented
    /// can go. Rejections are permanent (`missing`, `deleted`, `too_large`,
    /// `invalid`), so those rows are dropped too: retrying could only produce the
    /// same answer.
    fn finish_push(
        &mut self,
        results: Vec<clipnote_sync_protocol::CommandResult>,
    ) -> Result<(), String> {
        let Some(in_flight) = self.pending.take() else {
            debug!("[live-sync] ignoring a pushed reply with nothing in flight");
            return Ok(());
        };
        let rejected: Vec<_> = results.iter().filter(|r| !r.ok).collect();
        for result in &rejected {
            debug!(
                "[live-sync] command {} rejected: {:?}",
                result.cid, result.reason
            );
        }
        if !rejected.is_empty() {
            warn!(
                "[live-sync] {} of {} command(s) rejected by the server",
                rejected.len(),
                in_flight.sent.len()
            );
        }
        let acked: Vec<(i64, i64)> = in_flight.sent.iter().map(|(_, ack)| *ack).collect();
        let state = self.state();
        outbox::ack(&state, &acked, &in_flight.dropped)?;
        Ok(())
    }

    async fn apply_snapshot(
        &mut self,
        seq: u64,
        entries: Vec<clipnote_sync_protocol::SyncEntry>,
        meta: Vec<clipnote_sync_protocol::Meta>,
        done: bool,
    ) -> Result<(), String> {
        let images: Vec<i64> = entries
            .iter()
            .filter(|entry| entry.content_type == "image")
            .map(|entry| entry.content_hash)
            .collect();
        let blobs = self.fetch_blobs(&images).await;

        let mut ops: Vec<Op> = entries
            .into_iter()
            .map(|entry| Op {
                seq: 0,
                at: 0,
                device_id: "snapshot".into(),
                op: OpBody::Upsert { entry },
            })
            .collect();
        for section in meta {
            ops.push(Op {
                seq: 0,
                at: 0,
                device_id: "snapshot".into(),
                op: OpBody::Meta { meta: section },
            });
        }

        // Intermediate chunks leave the cursor where it was; only the last one
        // moves it, so a connection that dies mid-snapshot simply replays.
        let target = if done { seq } else { self.cursor.unwrap_or(0) };
        let applied = {
            let state = self.state();
            apply::apply_batch(&state, &ops, &blobs, target)?
        };
        self.cursor = Some(target);
        self.cleanup(&blobs);
        if applied.entries > 0 || applied.settings > 0 || applied.deletions > 0 {
            notify_history_changed(self.app);
        }

        if done {
            info!("[live-sync] snapshot applied at seq {seq}");
        }
        Ok(())
    }

    async fn apply_ops<S>(&mut self, sink: &mut S, ops: Vec<Op>) -> Result<(), String>
    where
        S: futures_util::Sink<Message> + Unpin,
        S::Error: std::fmt::Display,
    {
        let fresh = ops_after(ops, self.cursor);
        if fresh.is_empty() {
            return Ok(());
        }
        let last = fresh[fresh.len() - 1].seq;

        let images: Vec<i64> = fresh
            .iter()
            .filter_map(|op| match &op.op {
                OpBody::Upsert { entry } if entry.content_type == "image" => {
                    Some(entry.content_hash)
                }
                _ => None,
            })
            .collect();
        let blobs = self.fetch_blobs(&images).await;

        let applied = {
            let state = self.state();
            apply::apply_batch(&state, &fresh, &blobs, last)?
        };
        self.cursor = Some(last);
        self.cleanup(&blobs);
        if applied.entries > 0 || applied.settings > 0 || applied.deletions > 0 {
            notify_history_changed(self.app);
        }

        super::send_message(sink, &ClientMessage::Ack { seq: last }).await?;
        Ok(())
    }

    async fn fetch_blobs(&self, hashes: &[i64]) -> HashMap<i64, PathBuf> {
        let mut out = HashMap::new();
        if !hashes.is_empty() {
            let _ = std::fs::create_dir_all(&self.temp_dir);
        }
        for hash in hashes {
            match self.fetch_blob(*hash).await {
                Ok(path) => {
                    out.insert(*hash, path);
                }
                Err(e) => warn!("[live-sync] image {hash} could not be downloaded: {e}"),
            }
        }
        out
    }

    async fn fetch_blob(&self, hash: i64) -> Result<PathBuf, String> {
        let url = format!("{}{}", self.http_base, blob_path(hash));
        let response = self
            .http
            .get(&url)
            .bearer_auth(&self.config.key)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        let path = self.temp_dir.join(format!("{hash}.blob"));
        std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// The temporary downloads are only needed until `apply` has copied them into
    /// `attachments/`.
    fn cleanup(&self, blobs: &HashMap<i64, PathBuf>) {
        for path in blobs.values() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(seq: u64) -> Op {
        Op {
            seq,
            at: 0,
            device_id: "d".into(),
            op: OpBody::Delete { hash: seq as i64 },
        }
    }

    #[test]
    fn a_first_connection_takes_every_op() {
        let kept = ops_after(vec![op(1), op(2)], None);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn a_replayed_op_is_dropped_but_newer_ones_are_kept() {
        // The server resends from the cursor, so the op at the cursor itself
        // arrives again; applying it twice must not move anything.
        let kept = ops_after(vec![op(3), op(4), op(5)], Some(3));
        assert_eq!(kept.iter().map(|o| o.seq).collect::<Vec<_>>(), vec![4, 5]);
    }

    #[test]
    fn the_cursor_is_never_walked_backwards() {
        let kept = ops_after(vec![op(1), op(2)], Some(9));
        assert!(kept.is_empty());
    }
}
