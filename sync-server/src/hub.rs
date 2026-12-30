// SPDX-License-Identifier: GPL-3.0-or-later
//! Live connections and the fan-out of changes.
//!
//! One entry per device. A connection that cannot keep up is dropped rather
//! than buffered: it reconnects and resumes from its own cursor, which is the
//! only thing correctness depends on.

use std::collections::HashMap;
use std::sync::Mutex;

use clipnote_sync_protocol::{Limits, Op, ServerMessage};
use log::warn;
use tokio::sync::mpsc;

/// Depth of one connection's queue. Enough to absorb a burst of changes while
/// the session is sending its initial stream, small enough that a wedged
/// client is noticed at once.
const QUEUE: usize = 16;

struct Entry {
    token: u64,
    tx: mpsc::Sender<ServerMessage>,
}

pub struct Hub {
    inner: Mutex<HashMap<String, Entry>>,
    next_token: Mutex<u64>,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            next_token: Mutex::new(1),
        }
    }

    /// Register a connection, returning its token and the sender of any
    /// connection it replaces. The previous connection is told to stop.
    pub fn register(&self, device_id: &str) -> (u64, mpsc::Receiver<ServerMessage>, Option<mpsc::Sender<ServerMessage>>) {
        let token = {
            let mut next = self.next_token.lock().unwrap_or_else(|e| e.into_inner());
            let token = *next;
            *next += 1;
            token
        };
        let (tx, rx) = mpsc::channel(QUEUE);
        let previous = {
            let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(
                device_id.to_string(),
                Entry {
                    token,
                    tx: tx.clone(),
                },
            )
            .map(|old| old.tx)
        };
        (token, rx, previous)
    }

    /// Remove a connection, but only if it is still the current one for that
    /// device — a newer connection must not be evicted by an older one leaving.
    pub fn unregister(&self, device_id: &str, token: u64) {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if map.get(device_id).map(|e| e.token) == Some(token) {
            map.remove(device_id);
        }
    }

    pub fn is_online(&self, device_id: &str) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(device_id)
    }

    /// Deliver changes to every live connection.
    ///
    /// A connection whose queue is full is removed; dropping the sender closes
    /// its channel, its session sees the end of the stream and closes the
    /// socket. That is the "disconnect a slow client" rule, without needing to
    /// reach into another task.
    /// Deliver changes to every live connection except `except`, whose session
    /// writes the same ops to its own socket so it sees them before the reply
    /// to its own command.
    ///
    /// A connection whose queue is full is removed; dropping the sender closes
    /// its channel, its session sees the end of the stream and closes the
    /// socket. That is the "disconnect a slow client" rule, without needing to
    /// reach into another task.
    pub fn broadcast_except(&self, except: Option<&str>, ops: &[Op], limits: Limits) {
        if ops.is_empty() {
            return;
        }
        let chunk = limits.max_items.max(1);
        let mut dead: Vec<String> = Vec::new();
        {
            let map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for (device_id, entry) in map.iter() {
                if Some(device_id.as_str()) == except {
                    continue;
                }
                for group in ops.chunks(chunk) {
                    let message = ServerMessage::Ops {
                        ops: group.to_vec(),
                    };
                    match entry.tx.try_send(message) {
                        Ok(()) => {}
                        Err(mpsc::error::TrySendError::Full(_)) => {
                            warn!("dropping connection for {device_id}: it cannot keep up");
                            dead.push(device_id.clone());
                            break;
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => {
                            dead.push(device_id.clone());
                            break;
                        }
                    }
                }
            }
        }
        if !dead.is_empty() {
            let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for device_id in dead {
                map.remove(&device_id);
            }
        }
    }

    /// Ask every connection of a device except one to go away, used when a
    /// device reconnects.
    pub fn supersede(&self, previous: mpsc::Sender<ServerMessage>) {
        let _ = previous.try_send(ServerMessage::Error {
            code: clipnote_sync_protocol::ErrorCode::Superseded,
            message: "another connection for this device took over".into(),
            fatal: true,
        });
        // Dropping the sender closes the channel, so the session exits even if
        // the notice could not be queued.
    }
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}
