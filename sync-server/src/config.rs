// SPDX-License-Identifier: GPL-3.0-or-later
//! Server configuration.
//!
//! Retentions are `Duration` rather than day counts so tests can drive
//! compaction with values of milliseconds.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use clipnote_sync_protocol::Limits;

#[derive(Debug, Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub data_dir: PathBuf,
    /// The access key in plaintext. Only its SHA-256 is stored on disk; this
    /// value lives in memory for the process lifetime so the constant-time
    /// comparison never has to hash on the request path.
    pub key: String,
    pub limits: Limits,
    /// How long the change log is kept. Devices whose cursor predates it are
    /// sent a snapshot instead.
    pub log_retention: Duration,
    /// How long a deleted entry is remembered as deleted, so a device that was
    /// offline cannot push it back.
    pub tombstone_retention: Duration,
    pub ping_interval: Duration,
    pub pong_timeout: Duration,
}

impl Config {
    pub fn new(data_dir: PathBuf, listen: SocketAddr, key: String) -> Self {
        Self {
            listen,
            data_dir,
            key,
            limits: Limits::default(),
            log_retention: Duration::from_secs(30 * 24 * 3600),
            tombstone_retention: Duration::from_secs(180 * 24 * 3600),
            ping_interval: Duration::from_secs(30),
            // Generous on purpose: the answer only has to prove the socket is
            // still there. A device applying a large snapshot or downloading
            // image blobs does not read its socket for tens of seconds, and a
            // timeout that short drops a working connection mid-sync.
            pong_timeout: Duration::from_secs(120),
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("clipnote-server.db")
    }

    pub fn blobs_dir(&self) -> PathBuf {
        self.data_dir.join("blobs")
    }
}
