// SPDX-License-Identifier: GPL-3.0-or-later
//! Wire types shared by the ClipNote desktop client and `clipnote-server`.
//!
//! Everything that crosses the wire between a device and the sync server is
//! defined here exactly once, so the two sides cannot drift apart.
//!
//! The entry and meta data types double as the WebDAV op format. Their field
//! names are frozen: a golden test in this crate pins the JSON, and the WebDAV
//! sync keeps reading and writing the same shapes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Protocol major version. A device and a server only talk to each other when
/// these match. Additive changes keep the number and use optional fields.
pub const PROTOCOL_VERSION: u32 = 1;

/// Path of the WebSocket endpoint on the server.
pub const WS_PATH: &str = "/v1/sync";

// ── Data ────────────────────────────────────────────────────────────────────

/// One clipboard entry as it travels between devices. Identity is
/// `content_hash`: an entry with the same hash on two devices is the same entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub content: String,
    pub content_type: String,
    pub content_hash: i64,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub is_pinned: bool,
    pub use_count: i32,
    pub rich_content: String,
    pub html_content: Option<String>,
    pub is_sensitive: bool,
    pub link_title: String,
    pub favicon_url: String,
    pub tags: Vec<String>,
    /// Name of the image data block on the server, for `image` entries.
    pub blob_hash: Option<String>,
    pub blob_size: Option<u64>,
}

/// A deletion in the WebDAV op format. The live sync protocol has no use for
/// it: a deletion is an [`OpBody::Delete`] that needs nothing but the hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncDeletion {
    pub content_hash: i64,
    pub content_type: String,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSavedTag {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSnippetGroup {
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSnippet {
    pub group_name: String,
    pub content: String,
    pub title: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFileGroup {
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFileFavorite {
    pub group_name: String,
    pub path: String,
    pub name: String,
    pub is_folder: bool,
    pub sort_order: i32,
}

// ── Meta: settings, tags, snippets, file favorites ──────────────────────────

/// The four kinds of data that are synced as a whole rather than entry by
/// entry. Each one is replaced in full by the most recent version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetaSection {
    Settings,
    SavedTags,
    Snippets,
    FileFavorites,
}

/// Every section, in a fixed order.
pub const META_SECTIONS: [MetaSection; 4] = [
    MetaSection::Settings,
    MetaSection::SavedTags,
    MetaSection::Snippets,
    MetaSection::FileFavorites,
];

/// A snapshot of one [`MetaSection`]. Exactly the fields that belong to the
/// section are `Some`; the others are left out of the JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub section: MetaSection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_tags: Option<Vec<SyncSavedTag>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet_groups: Option<Vec<SyncSnippetGroup>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippets: Option<Vec<SyncSnippet>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_groups: Option<Vec<SyncFileGroup>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_favorites: Option<Vec<SyncFileFavorite>>,
}

impl Meta {
    pub fn settings(map: BTreeMap<String, String>) -> Self {
        Self {
            section: MetaSection::Settings,
            settings: Some(map),
            saved_tags: None,
            snippet_groups: None,
            snippets: None,
            file_groups: None,
            file_favorites: None,
        }
    }

    pub fn saved_tags(tags: Vec<SyncSavedTag>) -> Self {
        Self {
            section: MetaSection::SavedTags,
            settings: None,
            saved_tags: Some(tags),
            snippet_groups: None,
            snippets: None,
            file_groups: None,
            file_favorites: None,
        }
    }

    pub fn snippets(groups: Vec<SyncSnippetGroup>, snippets: Vec<SyncSnippet>) -> Self {
        Self {
            section: MetaSection::Snippets,
            settings: None,
            saved_tags: None,
            snippet_groups: Some(groups),
            snippets: Some(snippets),
            file_groups: None,
            file_favorites: None,
        }
    }

    pub fn file_favorites(groups: Vec<SyncFileGroup>, favorites: Vec<SyncFileFavorite>) -> Self {
        Self {
            section: MetaSection::FileFavorites,
            settings: None,
            saved_tags: None,
            snippet_groups: None,
            snippets: None,
            file_groups: Some(groups),
            file_favorites: Some(favorites),
        }
    }
}

// ── Changes: server → device ────────────────────────────────────────────────

/// A change that took effect on the server. Every device applies these in
/// [`Op::seq`] order, so they all end up in the same state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    /// Global, strictly increasing, assigned by the server.
    pub seq: u64,
    /// Server wall-clock time in milliseconds since the Unix epoch.
    pub at: i64,
    /// The device whose command caused the change.
    pub device_id: String,
    pub op: OpBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpBody {
    /// The entry's complete current state. Devices set the entry to this
    /// without merging anything of their own.
    Upsert { entry: SyncEntry },
    Delete { hash: i64 },
    Meta { meta: Meta },
}

// ── Commands: device → server ───────────────────────────────────────────────

/// What a device wants the server to do. The server answers each one with a
/// [`CommandResult`] that names the same `cid`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub cid: i64,
    pub cmd: CommandBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandBody {
    /// A new entry, or a change to its tags, link title or rich text. It does
    /// not change the pinned state of an entry the server already has.
    Upsert { entry: SyncEntry },
    Delete { hash: i64 },
    /// Pin state only changes through this command, so it cannot bring back an
    /// entry that was deleted on the server.
    SetPinned { hash: i64, pinned: bool },
    Meta { meta: Meta },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    /// `set_pinned` on an entry the server has never seen.
    Missing,
    /// `set_pinned` on an entry the server has deleted.
    Deleted,
    TooLarge,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    pub cid: i64,
    pub ok: bool,
    /// The change the command produced, when it produced one.
    pub seq: Option<u64>,
    pub reason: Option<RejectReason>,
}

// ── Messages ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub app_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub id: String,
    pub name: String,
    pub app_version: String,
    pub last_seen_at: i64,
    pub online: bool,
}

/// `delta`: the server sends the changes after the device's cursor.
/// `snapshot`: the device is too far behind, so the server sends its whole
/// current state instead and the device restarts from that point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResumeMode {
    Delta,
    Snapshot,
}

/// Size caps the server enforces. It reports them in `welcome` so devices can
/// avoid sending what would be rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// Changes or commands per message.
    pub max_items: usize,
    /// Serialised size of one entry.
    pub max_entry_bytes: usize,
    /// Size of one image data block.
    pub max_blob_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_items: DEFAULT_MAX_ITEMS,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
            max_blob_bytes: DEFAULT_MAX_BLOB_BYTES,
        }
    }
}

pub const DEFAULT_MAX_ITEMS: usize = 200;
pub const DEFAULT_MAX_ENTRY_BYTES: usize = 16 * 1024 * 1024;
pub const DEFAULT_MAX_BLOB_BYTES: usize = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The protocol versions do not match.
    Version,
    Unauthorized,
    /// Another connection for the same device took over.
    Superseded,
    BadMessage,
    Internal,
}

/// Device → server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// First message on every connection. `cursor` is the last `seq` the device
    /// has applied, or `None` when it has never synced with a server.
    Hello {
        v: u32,
        device: DeviceInfo,
        cursor: Option<u64>,
        /// Set by the settings screen's "test" button. The server answers the
        /// handshake so the client can prove the address and key work, but must not
        /// record the device or register it with the hub: a probe that did either
        /// would show up in every device list forever and would supersede the real
        /// connection this machine already has.
        ///
        /// Optional on the wire, so a server that predates it still reads the
        /// message (and treats it as an ordinary connection).
        #[serde(default, skip_serializing_if = "is_false")]
        probe: bool,
    },
    Ack { seq: u64 },
    Push { cmds: Vec<Command> },
    /// Sent right after `welcome`, on every connection — not only after a
    /// snapshot. The server answers with what it has never seen and what it
    /// has deleted, which is the only way entries kept while this device was
    /// offline can be uploaded. Any `delta` resume skips the snapshot, so a
    /// device that only reported after one would never mention them.
    Inventory { hashes: Vec<i64> },
    Pong,
}

/// Server → device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        v: u32,
        server_version: String,
        /// Identifies the server's data set. A different value means the
        /// device's cursor refers to another history and must be discarded.
        server_id: String,
        mode: ResumeMode,
        limits: Limits,
        devices: Vec<DeviceStatus>,
    },
    /// One chunk of the full state. `seq` is the same on every chunk and is
    /// where the device continues with [`ServerMessage::Ops`].
    Snapshot {
        seq: u64,
        entries: Vec<SyncEntry>,
        meta: Vec<Meta>,
        done: bool,
    },
    Ops { ops: Vec<Op> },
    Pushed { results: Vec<CommandResult> },
    Inventory {
        /// Hashes the server has never seen: the device should send them.
        missing: Vec<i64>,
        /// Hashes the server has deleted: the device should drop them.
        deleted: Vec<i64>,
    },
    Ping,
    Error {
        code: ErrorCode,
        message: String,
        fatal: bool,
    },
}

// ── Image data blocks ───────────────────────────────────────────────────────

/// Name of the data block for an entry hash. It is the hash in decimal, which
/// is also the only thing that ever appears in a blob path, so no user-supplied
/// text can reach the file system.
pub fn blob_name(hash: i64) -> String {
    hash.to_string()
}

/// Inverse of [`blob_name`]. Returns `None` for anything that is not a plain
/// decimal integer, which is what keeps blob paths from being walked.
pub fn parse_blob_name(name: &str) -> Option<i64> {
    let digits = name.strip_prefix('-').unwrap_or(name);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse::<i64>().ok()
}

/// Server path of a data block, for the HTTP `HEAD`, `GET` and `PUT` requests.
pub fn blob_path(hash: i64) -> String {
    format!("/v1/blobs/{}", hash)
}

// ── Encoding helpers ────────────────────────────────────────────────────────

pub fn to_json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string(value)
}

pub fn from_json<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T, serde_json::Error> {
    serde_json::from_str(text)
}

/// Serde helper for the boolean fields that are only interesting when true.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Serialised size of a value, for the size caps. A value that cannot be
/// serialised counts as infinitely large, so it is rejected rather than sent.
pub fn encoded_len<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map(|v| v.len()).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry() -> SyncEntry {
        SyncEntry {
            content: "hello".into(),
            content_type: "text".into(),
            content_hash: 42,
            source_app: "Weixin".into(),
            timestamp: 1_700_000_000_000,
            preview: "hel".into(),
            is_pinned: false,
            use_count: 3,
            rich_content: String::new(),
            html_content: None,
            is_sensitive: false,
            link_title: String::new(),
            favicon_url: String::new(),
            tags: vec!["a".into()],
            blob_hash: None,
            blob_size: None,
        }
    }

    fn sample_meta() -> Meta {
        let mut map = BTreeMap::new();
        map.insert("theme".to_string(), "dark".to_string());
        Meta::settings(map)
    }

    #[test]
    fn entry_json_is_frozen() {
        // The WebDAV op format depends on these exact names.
        let json = to_json(&sample_entry()).unwrap();
        assert_eq!(
            json,
            r#"{"content":"hello","content_type":"text","content_hash":42,"source_app":"Weixin","timestamp":1700000000000,"preview":"hel","is_pinned":false,"use_count":3,"rich_content":"","html_content":null,"is_sensitive":false,"link_title":"","favicon_url":"","tags":["a"],"blob_hash":null,"blob_size":null}"#
        );
    }

    #[test]
    fn message_json_is_frozen() {
        let hello = to_json(&ClientMessage::Hello {
            v: 1,
            device: DeviceInfo {
                id: "d1".into(),
                name: "pc".into(),
                app_version: "0.2.0".into(),
            },
            cursor: Some(7),
            probe: false,
        })
        .unwrap();
        assert_eq!(
            hello,
            r#"{"type":"hello","v":1,"device":{"id":"d1","name":"pc","app_version":"0.2.0"},"cursor":7}"#
        );
        // The probe flag is additive: it must not appear on an ordinary hello, or
        // every server would see a field it did not ask for, and the frozen JSON
        // above would silently change.
        let probe = to_json(&ClientMessage::Hello {
            v: 1,
            device: DeviceInfo {
                id: "probe".into(),
                name: "probe".into(),
                app_version: "0.2.0".into(),
            },
            cursor: None,
            probe: true,
        })
        .unwrap();
        assert!(
            probe.ends_with(r#""probe":true}"#),
            "a probe must be announced: {probe}"
        );


        let ops = to_json(&ServerMessage::Ops {
            ops: vec![Op {
                seq: 8,
                at: 5,
                device_id: "d1".into(),
                op: OpBody::Delete { hash: -7 },
            }],
        })
        .unwrap();
        assert_eq!(
            ops,
            r#"{"type":"ops","ops":[{"seq":8,"at":5,"device_id":"d1","op":{"kind":"delete","hash":-7}}]}"#
        );

        let push = to_json(&ClientMessage::Push {
            cmds: vec![Command {
                cid: 3,
                cmd: CommandBody::SetPinned { hash: 42, pinned: true },
            }],
        })
        .unwrap();
        assert_eq!(
            push,
            r#"{"type":"push","cmds":[{"cid":3,"cmd":{"kind":"set_pinned","hash":42,"pinned":true}}]}"#
        );
    }
    #[test]
    fn every_client_message_round_trips() {
        let samples = vec![
            ClientMessage::Hello {
                v: PROTOCOL_VERSION,
                device: DeviceInfo::default_like("d1"),
                cursor: None,
                probe: false,
            },
            ClientMessage::Ack { seq: 9 },
            ClientMessage::Push {
                cmds: vec![
                    Command {
                        cid: 1,
                        cmd: CommandBody::Upsert {
                            entry: sample_entry(),
                        },
                    },
                    Command {
                        cid: 2,
                        cmd: CommandBody::Delete { hash: -5 },
                    },
                    Command {
                        cid: 3,
                        cmd: CommandBody::SetPinned {
                            hash: 42,
                            pinned: true,
                        },
                    },
                    Command {
                        cid: 4,
                        cmd: CommandBody::Meta {
                            meta: sample_meta(),
                        },
                    },
                ],
            },
            ClientMessage::Inventory {
                hashes: vec![1, 2, -3],
            },
            ClientMessage::Pong,
        ];
        for msg in samples {
            let back: ClientMessage = from_json(&to_json(&msg).unwrap()).unwrap();
            assert_eq!(back, msg);
        }
    }

    #[test]
    fn every_server_message_round_trips() {
        let samples = vec![
            ServerMessage::Welcome {
                v: PROTOCOL_VERSION,
                server_version: "0.1.0".into(),
                server_id: "s1".into(),
                mode: ResumeMode::Snapshot,
                limits: Limits::default(),
                devices: vec![DeviceStatus {
                    id: "d2".into(),
                    name: "laptop".into(),
                    app_version: "0.2.0".into(),
                    last_seen_at: 1,
                    online: false,
                }],
            },
            ServerMessage::Snapshot {
                seq: 3,
                entries: vec![sample_entry()],
                meta: vec![sample_meta()],
                done: true,
            },
            ServerMessage::Ops {
                ops: vec![
                    Op {
                        seq: 4,
                        at: 1,
                        device_id: "d1".into(),
                        op: OpBody::Upsert {
                            entry: sample_entry(),
                        },
                    },
                    Op {
                        seq: 5,
                        at: 1,
                        device_id: "d1".into(),
                        op: OpBody::Delete { hash: -5 },
                    },
                    Op {
                        seq: 6,
                        at: 1,
                        device_id: "d1".into(),
                        op: OpBody::Meta {
                            meta: sample_meta(),
                        },
                    },
                ],
            },
            ServerMessage::Pushed {
                results: vec![
                    CommandResult {
                        cid: 1,
                        ok: true,
                        seq: Some(4),
                        reason: None,
                    },
                    CommandResult {
                        cid: 2,
                        ok: false,
                        seq: None,
                        reason: Some(RejectReason::Deleted),
                    },
                ],
            },
            ServerMessage::Inventory {
                missing: vec![7],
                deleted: vec![8],
            },
            ServerMessage::Ping,
            ServerMessage::Error {
                code: ErrorCode::Version,
                message: "unsupported".into(),
                fatal: true,
            },
        ];
        for msg in samples {
            let back: ServerMessage = from_json(&to_json(&msg).unwrap()).unwrap();
            assert_eq!(back, msg);
        }
    }

    #[test]
    fn meta_only_carries_its_own_section() {
        let json = to_json(&Meta::saved_tags(vec![SyncSavedTag {
            name: "work".into(),
            color: None,
        }]))
        .unwrap();
        assert_eq!(
            json,
            r#"{"section":"saved_tags","saved_tags":[{"name":"work","color":null}]}"#
        );
        assert_eq!(META_SECTIONS.len(), 4);
    }

    #[test]
    fn every_reject_reason_and_error_code_has_a_stable_name() {
        let reasons: Vec<RejectReason> =
            from_json(r#"["missing","deleted","too_large","invalid"]"#).unwrap();
        assert_eq!(reasons.len(), 4);
        let codes: Vec<ErrorCode> =
            from_json(r#"["version","unauthorized","superseded","bad_message","internal"]"#)
                .unwrap();
        assert_eq!(codes.len(), 5);
    }

    #[test]
    fn blob_names_are_decimal_and_parse_back() {
        assert_eq!(blob_name(42), "42");
        assert_eq!(blob_name(-7), "-7");
        assert_eq!(blob_path(-7), "/v1/blobs/-7");
        assert_eq!(parse_blob_name("42"), Some(42));
        assert_eq!(parse_blob_name("-7"), Some(-7));
        for bad in ["", "-", "+7", "7a", "../7", " 7", "9223372036854775808"] {
            assert_eq!(parse_blob_name(bad), None, "{bad:?} must not parse");
        }
    }

    #[test]
    fn encoded_len_measures_the_serialised_form() {
        assert_eq!(encoded_len(&sample_entry()), to_json(&sample_entry()).unwrap().len());
        assert_eq!(Limits::default().max_items, 200);
    }

    impl DeviceInfo {
        fn default_like(id: &str) -> DeviceInfo {
            DeviceInfo {
                id: id.into(),
                name: "pc".into(),
                app_version: "0.2.0".into(),
            }
        }
    }
}
