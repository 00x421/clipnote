// SPDX-License-Identifier: GPL-3.0-or-later
//! `clipnote-server`: the real-time sync server behind ClipNote's live sync.
//!
//! Single tenant by design: one access key, one data set, a handful of devices
//! owned by one person. The server is the authority — every state change it
//! accepts gets a global, strictly increasing `seq`, and all devices apply the
//! changes in that order, so they converge.
//!
//! See `docs/live-sync.md` for the design.

mod auth;
mod blob;
mod config;
mod db;
mod hub;
mod router;
mod server;
mod session;

pub use config::Config;
pub use db::{Db, DbHandle};
pub use server::Server;
