// SPDX-License-Identifier: GPL-3.0-or-later
//! Access control.
//!
//! One key, compared as SHA-256 digests in constant time. The digest of the
//! configured key is computed once; nothing on the request path hashes the
//! secret itself.
//!
//! Failed attempts are throttled per client IP. Behind the intended nginx
//! deployment every socket peer is loopback, so a loopback peer's
//! `X-Real-IP` is trusted — and only a loopback peer's, because a direct
//! client could otherwise pick its own identity and never be throttled.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Attempts allowed per window before an address is refused.
const MAX_FAILURES: u32 = 20;
const WINDOW: Duration = Duration::from_secs(60);
const BAN: Duration = Duration::from_secs(300);

pub struct Auth {
    expected: [u8; 32],
    failures: Mutex<HashMap<IpAddr, (u32, Instant, Option<Instant>)>>,
}

impl Auth {
    pub fn new(key: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(key.as_bytes());
        let expected: [u8; 32] = hasher.finalize().into();
        Self {
            expected,
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// True when the request carries the right bearer token.
    pub fn token_is_valid(&self, headers: &HeaderMap) -> bool {
        let Some(value) = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
        else {
            return false;
        };
        let Some(token) = value
            .strip_prefix("Bearer ")
            .or_else(|| value.strip_prefix("bearer "))
        else {
            return false;
        };
        let mut hasher = Sha256::new();
        hasher.update(token.trim().as_bytes());
        let given: [u8; 32] = hasher.finalize().into();
        self.expected.ct_eq(&given).into()
    }

    /// Combine the socket peer with the proxy header.
    pub fn client_ip(&self, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
        if peer.ip().is_loopback() {
            if let Some(forwarded) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
                if let Ok(ip) = forwarded.trim().parse::<IpAddr>() {
                    return ip;
                }
            }
        }
        peer.ip()
    }

    /// Refuse further attempts from an address that has failed too often.
    pub fn is_banned(&self, ip: IpAddr) -> bool {
        let map = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(&ip) {
            Some((_, _, Some(until))) => *until > Instant::now(),
            _ => false,
        }
    }

    pub fn record_failure(&self, ip: IpAddr) {
        let now = Instant::now();
        let mut map = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(ip).or_insert((0, now, None));
        if now.duration_since(entry.1) > WINDOW {
            entry.0 = 0;
            entry.1 = now;
        }
        entry.0 += 1;
        if entry.0 >= MAX_FAILURES {
            entry.2 = Some(now + BAN);
            log::warn!("too many failed authentications from {ip}; refusing for a while");
        }
    }

    pub fn record_success(&self, ip: IpAddr) {
        self.failures
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&ip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }

    #[test]
    fn accepts_only_the_exact_token() {
        let auth = Auth::new("s3cret");
        assert!(auth.token_is_valid(&headers(&[("authorization", "Bearer s3cret")])));
        assert!(!auth.token_is_valid(&headers(&[("authorization", "Bearer s3cre")])));
        // Surrounding whitespace is trimmed, so it is the same token.
        assert!(auth.token_is_valid(&headers(&[("authorization", "Bearer s3cret ")])));
        assert!(!auth.token_is_valid(&headers(&[("authorization", "s3cret")])));
        assert!(!auth.token_is_valid(&headers(&[])));
    }

    #[test]
    fn trusts_the_forwarded_address_only_from_loopback() {
        let auth = Auth::new("k");
        let forwarded = headers(&[("x-real-ip", "203.0.113.9")]);
        let loopback: SocketAddr = "127.0.0.1:5555".parse().unwrap();
        let remote: SocketAddr = "198.51.100.7:5555".parse().unwrap();
        assert_eq!(auth.client_ip(loopback, &forwarded).to_string(), "203.0.113.9");
        assert_eq!(auth.client_ip(remote, &forwarded).to_string(), "198.51.100.7");
    }

    #[test]
    fn bans_after_repeated_failures() {
        let auth = Auth::new("k");
        let ip: IpAddr = "203.0.113.9".parse().unwrap();
        for _ in 0..MAX_FAILURES {
            auth.record_failure(ip);
        }
        assert!(auth.is_banned(ip));
        auth.record_success(ip);
        assert!(!auth.is_banned(ip));
    }
}
