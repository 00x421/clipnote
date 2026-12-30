// SPDX-License-Identifier: GPL-3.0-or-later
//! Server entry point: open the database, build the routes, serve.

use std::net::SocketAddr;
use std::sync::Arc;

use crate::config::Config;
use crate::db;
use crate::hub::Hub;

/// A running server definition. Cheap to clone: everything shared is in an
/// `Arc`, and the database handle is a channel sender.
#[derive(Clone)]
pub struct Server {
    config: Arc<Config>,
    db: db::DbHandle,
    hub: Arc<Hub>,
}

impl Server {
    /// Open the data directory and prepare the database.
    ///
    /// Creates the directory, the blob directory, the database, and generates
    /// the `server_id` on first start. Compaction runs once at startup so a
    /// long-idle instance does not carry a huge log into its first connection.
    pub fn open(config: Config) -> Result<Self, String> {
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| format!("create {:?}: {e}", config.data_dir))?;
        std::fs::create_dir_all(config.blobs_dir())
            .map_err(|e| format!("create {:?}: {e}", config.blobs_dir()))?;
        let database = db::Db::open(&config.db_path())?;
        let server = Self {
            config: Arc::new(config),
            db: database.handle(),
            hub: Arc::new(Hub::new()),
        };
        server.compact_blocking()?;
        Ok(server)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn db(&self) -> db::DbHandle {
        self.db.clone()
    }

    pub fn hub(&self) -> Arc<Hub> {
        self.hub.clone()
    }

    pub fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    /// Expire old log rows and tombstones. Blocking; intended for startup.
    fn compact_blocking(&self) -> Result<(), String> {
        self.db.compact_now(
            self.config.log_retention,
            self.config.tombstone_retention,
        )
    }

    /// Run compaction and the blob sweep on a background timer.
    pub fn spawn_maintenance(&self) {
        let server = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(24 * 3600));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                if let Err(e) = server.compact_once().await {
                    log::warn!("compaction failed: {e}");
                }
                if let Err(e) = server.sweep_once().await {
                    log::warn!("blob sweep failed: {e}");
                }
            }
        });
    }

    pub async fn compact_once(&self) -> Result<(), String> {
        let log_retention = self.config.log_retention;
        let tombstone_retention = self.config.tombstone_retention;
        self.db
            .call(move |conn| db::compact(conn, log_retention, tombstone_retention))
            .await
    }

    pub async fn sweep_once(&self) -> Result<usize, String> {
        let dir = self.config.blobs_dir();
        let log_retention = self.config.log_retention;
        self.db
            .call(move |conn| db::sweep_blobs(conn, &dir, log_retention))
            .await
    }

    /// The router, ready to serve.
    pub fn router(&self) -> axum::Router {
        crate::router::build(self)
    }

    /// Serve on an already bound listener until the future is dropped.
    ///
    /// The listener is passed in rather than bound here so a caller that asked
    /// for port 0 can read the real port off it before serving — which is what
    /// the tests do, without a probe-then-bind race.
    pub async fn serve(self, listener: tokio::net::TcpListener) -> Result<(), String> {
        let addr: SocketAddr = listener.local_addr().map_err(|e| e.to_string())?;
        log::info!("clipnote-server listening on {addr}");
        self.spawn_maintenance();
        // Client addresses feed the auth throttle, so the service has to
        // expose the peer address to the extractors.
        axum::serve(
            listener,
            self.router()
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .map_err(|e| e.to_string())
    }
}
