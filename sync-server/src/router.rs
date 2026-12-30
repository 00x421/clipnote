// SPDX-License-Identifier: GPL-3.0-or-later
//! HTTP surface: the WebSocket endpoint, blob transfer, and a health check.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use log::warn;

use crate::auth::Auth;
use crate::blob;
use crate::hub::Hub;
use crate::server::Server;
use crate::session::{self, SessionContext};

#[derive(Clone)]
pub struct AppState {
    pub server: Server,
    pub hub: Arc<Hub>,
    pub auth: Arc<Auth>,
}

pub fn build(server: &Server) -> Router {
    let state = AppState {
        server: server.clone(),
        hub: server.hub(),
        auth: Arc::new(Auth::new(&server.config().key)),
    };
    Router::new()
        .route("/healthz", get(healthz))
        .route(clipnote_sync_protocol::WS_PATH, get(upgrade))
        .route("/v1/blobs/{hash}", get(download).head(head_blob).put(upload))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

/// Returns the peer and the client behind a proxy, after the ban check.
fn authenticate(
    state: &AppState,
    peer: SocketAddr,
    headers: &HeaderMap,
) -> Result<std::net::IpAddr, Response> {
    let ip = state.auth.client_ip(peer, headers);
    if state.auth.is_banned(ip) {
        return Err((StatusCode::TOO_MANY_REQUESTS, "too many failed attempts").into_response());
    }
    if !state.auth.token_is_valid(headers) {
        state.auth.record_failure(ip);
        return Err((StatusCode::UNAUTHORIZED, "bad access key").into_response());
    }
    state.auth.record_success(ip);
    Ok(ip)
}

async fn upgrade(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(response) = authenticate(&state, peer, &headers) {
        return response;
    }
    ws.on_upgrade(move |socket| async move {
        session::run(
            socket,
            SessionContext {
                server: state.server.clone(),
                hub: state.hub.clone(),
            },
        )
        .await;
    })
}

async fn head_blob(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> Response {
    if let Err(response) = authenticate(&state, peer, &headers) {
        return response;
    }
    let Some(hash) = blob::hash_from_segment(&hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let dir = state.server.config().blobs_dir();
    if blob::exists(&dir, hash) {
        StatusCode::OK.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn download(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> Response {
    if let Err(response) = authenticate(&state, peer, &headers) {
        return response;
    }
    let Some(hash) = blob::hash_from_segment(&hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let dir = state.server.config().blobs_dir();
    match blob::read(&dir, hash) {
        Ok(bytes) => (
            StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
            Body::from(bytes),
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn upload(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(hash): Path<String>,
    body: Body,
) -> Response {
    if let Err(response) = authenticate(&state, peer, &headers) {
        return response;
    }
    let Some(hash) = blob::hash_from_segment(&hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let dir = state.server.config().blobs_dir();
    let max = state.server.config().limits.max_blob_bytes;

    // Stream into the file, so an oversized body is refused as it arrives
    // instead of being buffered first.
    let stream = axum::body::to_bytes(body, max + 1).await;
    let bytes = match stream {
        Ok(bytes) => bytes,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    if bytes.len() > max {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    match blob::write_from(&dir, hash, &bytes[..], max) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            warn!("storing data block {hash} failed: {e}");
            if e.contains("exceeds") {
                StatusCode::PAYLOAD_TOO_LARGE.into_response()
            } else {
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }
}
