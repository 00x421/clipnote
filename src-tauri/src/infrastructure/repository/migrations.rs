// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{params, Result};
use log::info;

/// Single source of truth for the database schema.
///
/// Every schema object (tables, FTS virtual table, triggers, indexes, and
/// singleton configuration rows) is defined here using `IF NOT EXISTS` /
/// `OR IGNORE` so the batch is safe to execute any number of times against
/// any state. Both `run_migrations` and `initialize_db_after_open` rely on
/// this — eliminating the dual-definition drift that caused the
/// `no such table: saved_tags` incident.
const IDENTITY_SCHEMA_SQL: &str = r#"
    -- ── Tables ───────────────────────────────────────────────
    CREATE TABLE IF NOT EXISTS clipboard_history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        content TEXT NOT NULL,
        content_type TEXT NOT NULL DEFAULT 'text',
        source_app TEXT DEFAULT '',
        timestamp INTEGER NOT NULL,
        preview TEXT NOT NULL,
        content_hash INTEGER NOT NULL DEFAULT 0,
        tags TEXT NOT NULL DEFAULT '[]',
        is_pinned INTEGER NOT NULL DEFAULT 0,
        use_count INTEGER NOT NULL DEFAULT 0,
        rich_content TEXT DEFAULT '',
        is_sensitive INTEGER NOT NULL DEFAULT 0,
        html_content TEXT,
        link_title TEXT DEFAULT '',
        favicon_url TEXT DEFAULT '',
        created_at INTEGER
    );

    -- Local only. No FTS or sync triggers on archived rows.
    CREATE TABLE IF NOT EXISTS clipboard_trash (
        id INTEGER PRIMARY KEY, deleted_at INTEGER NOT NULL,
        content TEXT NOT NULL, content_type TEXT NOT NULL, source_app TEXT,
        timestamp INTEGER NOT NULL, preview TEXT NOT NULL, content_hash INTEGER NOT NULL,
        tags TEXT NOT NULL, is_pinned INTEGER NOT NULL, use_count INTEGER NOT NULL,
        rich_content TEXT, html_content TEXT, link_title TEXT, favicon_url TEXT, created_at INTEGER
    );
    CREATE INDEX IF NOT EXISTS idx_trash_time ON clipboard_trash(deleted_at, id);

    CREATE TABLE IF NOT EXISTS snippet_groups (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS snippets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        group_id INTEGER REFERENCES snippet_groups(id) ON DELETE CASCADE,
        content TEXT NOT NULL,
        title TEXT DEFAULT '',
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS file_groups (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS file_favorites (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        group_id INTEGER REFERENCES file_groups(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        name TEXT NOT NULL,
        is_folder INTEGER NOT NULL DEFAULT 0,
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS saved_tags (
        name TEXT PRIMARY KEY,
        color TEXT,
        sort_order INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE IF NOT EXISTS entry_tags (
        entry_id INTEGER NOT NULL,
        tag TEXT NOT NULL,
        PRIMARY KEY (entry_id, tag)
    );

    CREATE TABLE IF NOT EXISTS sync_device (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        device_id TEXT NOT NULL,
        device_name TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS sync_upload_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        last_uploaded_id INTEGER NOT NULL DEFAULT 0,
        last_op_seq INTEGER NOT NULL DEFAULT 0,
        last_full_sync_ts INTEGER NOT NULL DEFAULT 0,
        last_incremental_ts INTEGER NOT NULL DEFAULT 0,
        failed_seqs TEXT NOT NULL DEFAULT '[]',
        poisoned_seqs TEXT NOT NULL DEFAULT '[]'
    );

    CREATE TABLE IF NOT EXISTS sync_tombstones (
        content_hash INTEGER NOT NULL,
        content_type TEXT NOT NULL DEFAULT 'text',
        deleted_at INTEGER NOT NULL,
        PRIMARY KEY (content_hash)
    );

    CREATE TABLE IF NOT EXISTS sync_applied_ops (
        device_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        applied_at INTEGER NOT NULL,
        PRIMARY KEY (device_id, seq)
    );

    -- ── Live-sync bookkeeping ──────────────────────────────
    -- sync_outbox holds "this entry changed" rows written by the outbox
    -- triggers; sync_live_state is a singleton with the cursor and the gate
    -- that keeps remote data from being queued right back.
    CREATE TABLE IF NOT EXISTS sync_outbox (
        content_hash INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        ver INTEGER NOT NULL DEFAULT 1
    );

    CREATE TABLE IF NOT EXISTS sync_live_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        server_id TEXT NOT NULL DEFAULT '',
        applied_seq INTEGER,
        apply_depth INTEGER NOT NULL DEFAULT 0,
        last_sync_ts INTEGER NOT NULL DEFAULT 0
    );

    -- ── FTS5 virtual table ───────────────────────────────────
    CREATE VIRTUAL TABLE IF NOT EXISTS clip_fts USING fts5(
        content, preview, tags, rich_content,
        content='clipboard_history',
        content_rowid='id',
        tokenize='trigram'
    );

    -- ── Triggers keeping clip_fts in sync ────────────────────
    CREATE TRIGGER IF NOT EXISTS clip_fts_insert AFTER INSERT ON clipboard_history BEGIN
        INSERT INTO clip_fts(rowid, content, preview, tags, rich_content)
            VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
    END;

    CREATE TRIGGER IF NOT EXISTS clip_fts_delete AFTER DELETE ON clipboard_history BEGIN
        INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content)
            VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
    END;

    -- Only rows whose indexed columns actually changed need a rebuild. Without
    -- this guard every UPDATE (use_count / timestamp / is_pinned bumps on paste
    -- and pin) re-tokenized the whole row, including rich_content.
    CREATE TRIGGER IF NOT EXISTS clip_fts_update AFTER UPDATE ON clipboard_history
    WHEN new.content IS NOT old.content
      OR new.preview IS NOT old.preview
      OR new.tags IS NOT old.tags
      OR COALESCE(new.rich_content, '') IS NOT COALESCE(old.rich_content, '')
    BEGIN
        INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content)
            VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
        INSERT INTO clip_fts(rowid, content, preview, tags, rich_content)
            VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
    END;

    -- ── Triggers feeding the live-sync outbox ──────────────
    -- The same idea as the FTS triggers: every write path that touches
    -- clipboard_history records "this entry changed" without having to know
    -- the sync exists, so nothing can forget to. Three guards keep the queue
    -- honest:
    --   * apply_depth is above zero while remote data or a local-only cleanup
    --     is being written, so neither comes back as an echo.
    --   * nothing is queued until live sync is enabled, so a local-only
    --     install never accumulates rows.
    --   * rows without a hash have no identity on the server and are skipped.
    -- ver counts how often a row was re-queued: the sender names the ver it
    -- answered, so an acknowledgement never drops a change made in flight.
    CREATE TRIGGER IF NOT EXISTS sync_outbox_insert AFTER INSERT ON clipboard_history
    WHEN new.content_hash <> 0
     AND (SELECT apply_depth FROM sync_live_state WHERE id = 1) = 0
     AND EXISTS (SELECT 1 FROM settings WHERE key = 'db.live_sync_enabled' AND value = 'true')
    BEGIN
        INSERT INTO sync_outbox (content_hash, kind, ver)
        VALUES (new.content_hash, 'upsert', 1)
        ON CONFLICT (content_hash) DO UPDATE SET kind = 'upsert', ver = sync_outbox.ver + 1;
    END;

    -- Only the fields the server cares about count as a change. use_count and
    -- timestamp are device-local: they ride along with the next real change
    -- instead of producing a change of their own on every paste.
    CREATE TRIGGER IF NOT EXISTS sync_outbox_update AFTER UPDATE ON clipboard_history
    WHEN old.content_hash = new.content_hash
     AND new.content_hash <> 0
     AND (old.is_pinned IS NOT new.is_pinned
          OR old.content IS NOT new.content
          OR old.tags IS NOT new.tags
          OR old.link_title IS NOT new.link_title
          OR old.favicon_url IS NOT new.favicon_url
          OR COALESCE(old.rich_content, '') IS NOT COALESCE(new.rich_content, '')
          OR COALESCE(old.html_content, '') IS NOT COALESCE(new.html_content, ''))
     AND (SELECT apply_depth FROM sync_live_state WHERE id = 1) = 0
     AND EXISTS (SELECT 1 FROM settings WHERE key = 'db.live_sync_enabled' AND value = 'true')
    BEGIN
        INSERT INTO sync_outbox (content_hash, kind, ver)
        VALUES (new.content_hash,
                CASE WHEN old.is_pinned IS NOT new.is_pinned
                          AND old.content IS new.content
                          AND old.tags IS new.tags
                          AND old.link_title IS new.link_title
                          AND old.favicon_url IS new.favicon_url
                          AND COALESCE(old.rich_content, '') IS COALESCE(new.rich_content, '')
                          AND COALESCE(old.html_content, '') IS COALESCE(new.html_content, '')
                     THEN 'pin' ELSE 'upsert' END,
                1)
        ON CONFLICT (content_hash) DO UPDATE SET
            -- A pin is part of the entry, so it folds into a pending full
            -- update instead of replacing it.
            kind = CASE WHEN excluded.kind = 'pin' AND sync_outbox.kind = 'upsert'
                        THEN 'upsert' ELSE excluded.kind END,
            ver = sync_outbox.ver + 1;
    END;

    CREATE TRIGGER IF NOT EXISTS sync_outbox_delete AFTER DELETE ON clipboard_history
    WHEN old.content_hash <> 0
     AND (SELECT apply_depth FROM sync_live_state WHERE id = 1) = 0
     AND EXISTS (SELECT 1 FROM settings WHERE key = 'db.live_sync_enabled' AND value = 'true')
    BEGIN
        INSERT INTO sync_outbox (content_hash, kind, ver)
        VALUES (old.content_hash, 'delete', 1)
        ON CONFLICT (content_hash) DO UPDATE SET kind = 'delete', ver = sync_outbox.ver + 1;
    END;

    -- ── Indexes ──────────────────────────────────────────────
    CREATE INDEX IF NOT EXISTS idx_clipboard_timestamp ON clipboard_history(timestamp DESC);
    -- Backs the list/search ordering `is_pinned DESC, timestamp DESC, id DESC`; without
    -- it every page falls back to a full scan plus a temp B-tree sort.
    CREATE INDEX IF NOT EXISTS idx_clipboard_pin_ts ON clipboard_history(is_pinned DESC, timestamp DESC, id DESC);
    CREATE INDEX IF NOT EXISTS idx_clipboard_hash ON clipboard_history(content_hash);
    CREATE INDEX IF NOT EXISTS idx_clipboard_type ON clipboard_history(content_type);
    CREATE INDEX IF NOT EXISTS idx_clipboard_app ON clipboard_history(source_app);
    CREATE INDEX IF NOT EXISTS idx_snippets_group ON snippets(group_id);
    CREATE INDEX IF NOT EXISTS idx_files_group ON file_favorites(group_id);
    CREATE INDEX IF NOT EXISTS idx_entry_tags_tag ON entry_tags(tag);
    CREATE INDEX IF NOT EXISTS idx_entry_tags_entry ON entry_tags(entry_id);

    -- ── Singleton rows required by cloud_sync ───────────────
    INSERT OR IGNORE INTO sync_device (id, device_id, device_name, created_at)
        VALUES (1, '', '', 0);
    INSERT OR IGNORE INTO sync_upload_state (id) VALUES (1);
    -- Cursor and echo gate for the live sync (see the outbox triggers).
    INSERT OR IGNORE INTO sync_live_state (id) VALUES (1);
"#;

/// Highest version reachable by `run_migrations`. Bump this in the same change
/// that appends a migration, so the sentinel test keeps asserting the real head
/// of the chain instead of a stale literal.
///
/// Only the test suite reads it, hence the allow: the release build would
/// otherwise warn about an unused constant.
#[cfg_attr(not(test), allow(dead_code))]
pub const LATEST_SCHEMA_VERSION: i32 = 20;

/// Apply the full idempotent schema. Creates every table, FTS virtual table,
/// trigger, index, and singleton row that the application expects, using
/// `IF NOT EXISTS` / `OR IGNORE` so it is safe to call on a fresh db, a
/// partially-migrated db, or a fully-migrated db.
///
/// This is the single source of truth — `run_migrations` (migration 1) and
/// `initialize_db_after_open` both call it, so they cannot drift apart.
pub fn apply_idempotent_schema(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(IDENTITY_SCHEMA_SQL)
}

/// Complete database initialization sequence — called from every db-open path.
///
/// Runs:
///   1. `run_migrations`   — version-gated data backfills and ALTERs
///   2. `apply_idempotent_schema` — self-heal: ensures every table, FTS,
///      trigger, index, and singleton row exists regardless of how the db
///      file landed on disk (handles partial/corrupt restores, manual file
///      copies, and any other path that bypassed migrations)
///   3. `seed_default_settings` / `seed_default_snippets` — idempotent seeders
///   4. FTS rebuild — keeps the search index in sync with clipboard_history
///      rows. Logs on failure instead of swallowing, so a missing clip_fts
///      (shouldn't happen after step 2, but defensive) surfaces visibly.
pub fn initialize_db_after_open(conn: &rusqlite::Connection) -> Result<bool> {
    run_migrations(conn)?;
    apply_idempotent_schema(conn)?;
    seed_default_settings(conn)?;
    seed_default_snippets(conn)?;

    if let Err(e) = conn.execute("INSERT INTO clip_fts(clip_fts) VALUES('rebuild')", []) {
        log::warn!("FTS rebuild failed, retaining LIKE fallback: {}", e);
        return Ok(false);
    }
    // Older word tokenizers can miss substrings even after a successful rebuild.
    conn.query_row(
        "SELECT instr(lower(sql), 'trigram') > 0 FROM sqlite_master WHERE name = 'clip_fts'",
        [], |row| row.get(0),
    )
}

/// A restored or relocated database must not inherit the old reader's state.
pub fn open_history_reader(
    writer: &rusqlite::Connection,
    path: &std::path::Path,
) -> Result<rusqlite::Connection> {
    let ready = initialize_db_after_open(writer)?;
    let reader = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    reader.execute_batch("PRAGMA journal_mode = WAL;")?;
    if ready {
        mark_trigram_ready(&reader)?;
    }
    Ok(reader)
}

pub(super) fn mark_trigram_ready(reader: &rusqlite::Connection) -> Result<()> {
    reader.execute_batch("CREATE TEMP TABLE clip_trigram_ready (ready INTEGER)")
}

pub fn run_migrations(conn: &rusqlite::Connection) -> Result<()> {
    // SQLite defaults `foreign_keys` to OFF and the pragma is per connection, so
    // without this the `ON DELETE CASCADE` clauses on snippets/file_favorites do
    // nothing. Every open path funnels through `initialize_db_after_open` ->
    // `run_migrations` (startup, backup restore, data-dir migration, tests), so
    // setting it here covers all of them. It must stay outside a transaction:
    // several migrations below open one and the pragma is a no-op inside it.
    conn.execute("PRAGMA foreign_keys = ON", [])?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        )",
        [],
    )?;

    let starting_version: i32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // Migration 1: Initial baseline — all core tables, indexes, FTS, triggers.
    // Delegates to apply_idempotent_schema so the schema definition lives in
    // exactly one place (IDENTITY_SCHEMA_SQL).
    if starting_version < 1 {
        apply_idempotent_schema(conn)?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
    }

    // Migration 2: Add rich_content, is_sensitive, html_content columns
    if starting_version < 2 {
        let columns = [
            ("rich_content", "TEXT DEFAULT ''"),
            ("is_sensitive", "INTEGER NOT NULL DEFAULT 0"),
            ("html_content", "TEXT"),
        ];
        for (name, def) in columns {
            if !has_column(conn, "clipboard_history", name)? {
                conn.execute(
                    &format!("ALTER TABLE clipboard_history ADD COLUMN {} {}", name, def),
                    [],
                )?;
            }
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (2)", [])?;
    }

    // Migration 3: Tag management tables (saved_tags + entry_tags).
    // Tables and indexes are created by apply_idempotent_schema; this
    // migration only seeds the default system tags (version-gated so user
    // deletions are respected on subsequent boots).
    if starting_version < 3 {
        apply_idempotent_schema(conn)?;

        let _ = conn.execute(
            "INSERT OR IGNORE INTO saved_tags (name) VALUES ('sensitive')",
            [],
        );
        let _ = conn.execute(
            "INSERT OR IGNORE INTO saved_tags (name) VALUES ('密码')",
            [],
        );

        conn.execute("INSERT INTO schema_migrations (version) VALUES (3)", [])?;
    }

    // Migration 4: Backfill entry_tags from existing JSON tags
    if starting_version < 4 {
        conn.execute("BEGIN", [])?;
        let backfill = (|| -> Result<()> {
            let mut stmt = conn.prepare("SELECT id, tags FROM clipboard_history")?;
            let rows = stmt.query_map([], |row| {
                let id: i64 = row.get(0)?;
                let tags: Option<String> = row.get(1)?;
                Ok((id, tags.unwrap_or_else(|| "[]".to_string())))
            })?;

            for row in rows {
                let (id, tags_json) = row?;
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                for tag in tags {
                    let t = tag.trim();
                    if t.is_empty() {
                        continue;
                    }
                    conn.execute(
                        "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, ?2)",
                        params![id, t],
                    )?;
                }
            }
            Ok(())
        })();

        if let Err(err) = backfill {
            let _ = conn.execute("ROLLBACK", []);
            return Err(err);
        }
        conn.execute("COMMIT", [])?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (4)", [])?;
    }

    // Migration 5: Add link_title and favicon_url for URL entries
    if starting_version < 5 {
        let columns = [
            ("link_title", "TEXT DEFAULT ''"),
            ("favicon_url", "TEXT DEFAULT ''"),
        ];
        for (name, def) in columns {
            if !has_column(conn, "clipboard_history", name)? {
                conn.execute(
                    &format!("ALTER TABLE clipboard_history ADD COLUMN {} {}", name, def),
                    [],
                )?;
            }
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (5)", [])?;
    }

    // Migration 6: Ensure html_content column exists (safety for older DBs)
    if starting_version < 6 {
        if !has_column(conn, "clipboard_history", "html_content")? {
            conn.execute(
                "ALTER TABLE clipboard_history ADD COLUMN html_content TEXT",
                [],
            )?;
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (6)", [])?;
    }

    // Migration 7: Convert email/phone content types to text
    if starting_version < 7 {
        conn.execute(
            "UPDATE clipboard_history SET content_type = 'text' WHERE content_type IN ('email', 'phone')",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (7)", [])?;
    }

    // Migration 8: Update favicon URLs from Google to Yandex
    if starting_version < 8 {
        conn.execute(
            "UPDATE clipboard_history SET favicon_url = REPLACE(favicon_url, 'https://www.google.com/s2/favicons?domain=', 'https://favicon.yandex.net/favicon/v2/') WHERE favicon_url LIKE 'https://www.google.com/s2/favicons%'",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (8)", [])?;
    }

    // Migration 9: Backfill "sensitive" tag for entries flagged is_sensitive
    if starting_version < 9 {
        // Ensure table exists (defensive: migration 3 should have created it)
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS entry_tags (
                entry_id INTEGER NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (entry_id, tag)
            );
            CREATE INDEX IF NOT EXISTS idx_entry_tags_tag ON entry_tags (tag);
            CREATE INDEX IF NOT EXISTS idx_entry_tags_entry ON entry_tags (entry_id);",
        )?;

        // Fix tags column for sensitive entries with empty tags
        conn.execute(
            "UPDATE clipboard_history SET tags = '[\"sensitive\"]' WHERE is_sensitive = 1 AND tags = '[]'",
            [],
        )?;

        conn.execute("BEGIN", [])?;
        let backfill = (|| -> Result<()> {
            let mut stmt = conn.prepare(
                "SELECT id FROM clipboard_history WHERE is_sensitive = 1"
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
            for row in rows {
                let id: i64 = row?;
                conn.execute(
                    "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, 'sensitive')",
                    params![id],
                )?;
            }
            Ok(())
        })();
        if let Err(err) = backfill {
            let _ = conn.execute("ROLLBACK", []);
            return Err(err);
        }
        conn.execute("COMMIT", [])?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (9)", [])?;
    }

    // Migration 10: Add created_at column for first-copy tracking
    if starting_version < 10 {
        if !has_column(conn, "clipboard_history", "created_at")? {
            conn.execute(
                "ALTER TABLE clipboard_history ADD COLUMN created_at INTEGER",
                [],
            )?;
        }
        conn.execute(
            "UPDATE clipboard_history SET created_at = timestamp WHERE created_at IS NULL",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (10)", [])?;
    }

    // Migration 11: Cloud sync tables.
    // Tables AND singleton rows (sync_device id=1, sync_upload_state id=1)
    // are created by apply_idempotent_schema, so this migration is now a
    // no-op. The version record is still inserted so older binaries that
    // upgrade to this version don't try to recreate tables.
    if starting_version < 11 {
        apply_idempotent_schema(conn)?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (11)", [])?;
    }

    // Migration 12: Rebuild FTS to include rich_content for OCR text search
    if starting_version < 12 {
        conn.execute("BEGIN", [])?;
        let m12 = (|| -> Result<()> {
            conn.execute_batch(
                "
                DROP TABLE IF EXISTS clip_fts;
                CREATE VIRTUAL TABLE clip_fts USING fts5(
                    content, preview, tags, rich_content,
                    content='clipboard_history',
                    content_rowid='id',
                    tokenize='trigram'
                );
                INSERT INTO clip_fts(rowid, content, preview, tags, rich_content)
                    SELECT id, content, preview, tags, COALESCE(rich_content, '') FROM clipboard_history;

                DROP TRIGGER IF EXISTS clip_fts_insert;
                CREATE TRIGGER clip_fts_insert AFTER INSERT ON clipboard_history BEGIN
                    INSERT INTO clip_fts(rowid, content, preview, tags, rich_content) VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
                END;

                DROP TRIGGER IF EXISTS clip_fts_delete;
                CREATE TRIGGER clip_fts_delete AFTER DELETE ON clipboard_history BEGIN
                    INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content) VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
                END;

                DROP TRIGGER IF EXISTS clip_fts_update;
                CREATE TRIGGER clip_fts_update AFTER UPDATE ON clipboard_history BEGIN
                    INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content) VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
                    INSERT INTO clip_fts(rowid, content, preview, tags, rich_content) VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
                END;
                ",
            )?;
            Ok(())
        })();
        if let Err(err) = m12 {
            let _ = conn.execute("ROLLBACK", []);
            return Err(err);
        }
        conn.execute("COMMIT", [])?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (12)", [])?;
    }

    // Migration 13: Migrate privacy_protection boolean to privacy_categories JSON array
    if starting_version < 13 {
        let all_categories = serde_json::to_string(
            crate::services::sensitive_detector::PRIVACY_CATEGORY_IDS,
        )
        .unwrap_or_else(|_| "[]".to_string());

        let existing_value: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'privacy_protection'",
                [],
                |row| row.get(0),
            )
            .ok();

        let migrated = match existing_value.as_deref() {
            // Case-insensitive: accept "true"/"True"/"TRUE" plus common
            // boolean spellings that could have been written by other tools.
            Some(v) if v.eq_ignore_ascii_case("true")
                || v == "1"
                || v.eq_ignore_ascii_case("yes")
                || v.eq_ignore_ascii_case("on") =>
            {
                all_categories.clone()
            }
            _ => "[]".to_string(),
        };

        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES ('privacy_categories', ?1)",
            params![migrated],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (13)", [])?;
    }

    // Migration 14: Add sort_order to saved_tags for drag-reorder in tag manager.
    // Fresh dbs already have the column via IDENTITY_SCHEMA_SQL; this ALTER only
    // affects existing dbs that predate the column. Skipped if the column is
    // already present (e.g. partial restore from a v14+ backup that ran apply_idempotent_schema).
    if starting_version < 14 {
        if !has_column(conn, "saved_tags", "sort_order")? {
            conn.execute(
                "ALTER TABLE saved_tags ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (14)", [])?;
    }

    // Migration 15: Migrate pre-v0.1.12 users off retention_days=3 (the old
    // aggressive default that silently deleted ~990 entries on app launch).
    // Only touches value='3' (never-modified default); user-set values are preserved.
    if starting_version < 15 {
        conn.execute(
            "UPDATE settings SET value = '0'
             WHERE key = 'retention_days' AND value = '3'",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (15)", [])?;
    }

    // Migration 16: Add retry-queue columns to sync_upload_state.
    // failed_seqs: JSON array of op seqs that failed to upload and need retry.
    // poisoned_seqs: JSON array of op seqs that failed 3+ times, permanently skipped.
    if starting_version < 16 {
        if !has_column(conn, "sync_upload_state", "failed_seqs")? {
            conn.execute(
                "ALTER TABLE sync_upload_state ADD COLUMN failed_seqs TEXT NOT NULL DEFAULT '[]'",
                [],
            )?;
        }
        if !has_column(conn, "sync_upload_state", "poisoned_seqs")? {
            conn.execute(
                "ALTER TABLE sync_upload_state ADD COLUMN poisoned_seqs TEXT NOT NULL DEFAULT '[]'",
                [],
            )?;
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (16)", [])?;
    }

    // Migration 17: Stop rebuilding the FTS index on unrelated UPDATEs, and
    // index the list/sort ordering.
    //
    // `increment_use_count` / `toggle_pin` / dedup bump only touch
    // use_count, timestamp, source_app and is_pinned, but the old trigger had
    // no WHEN clause, so every paste re-tokenized the full row (content +
    // rich_content, which reaches ~100 KB on rich-text entries). The trigger
    // must be dropped first: `CREATE TRIGGER IF NOT EXISTS` would keep the
    // old definition in place.
    if starting_version < 17 {
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS clip_fts_update;
             CREATE TRIGGER clip_fts_update AFTER UPDATE ON clipboard_history
             WHEN new.content IS NOT old.content
               OR new.preview IS NOT old.preview
               OR new.tags IS NOT old.tags
               OR COALESCE(new.rich_content, '') IS NOT COALESCE(old.rich_content, '')
             BEGIN
                 INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content)
                     VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
                 INSERT INTO clip_fts(rowid, content, preview, tags, rich_content)
                     VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
             END;
             CREATE INDEX IF NOT EXISTS idx_clipboard_pin_ts
                 ON clipboard_history(is_pinned DESC, timestamp DESC, id DESC);",
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (17)", [])?;
    }

    // Migration 18: Purge child rows whose parent group is gone.
    //
    // `ON DELETE CASCADE` never fired because SQLite defaults foreign keys to
    // OFF and the pragma is per connection — so `delete_snippet_group` and
    // `delete_file_group`, which only delete the parent row, left every child
    // behind. The pragma is now set at the top of this function; this migration
    // cleans up what the old behaviour already produced.
    if starting_version < 18 {
        let orphaned_snippets = conn.execute(
            "DELETE FROM snippets
              WHERE group_id IS NOT NULL
                AND group_id NOT IN (SELECT id FROM snippet_groups)",
            [],
        )?;
        let orphaned_favorites = conn.execute(
            "DELETE FROM file_favorites
              WHERE group_id IS NOT NULL
                AND group_id NOT IN (SELECT id FROM file_groups)",
            [],
        )?;
        if orphaned_snippets > 0 || orphaned_favorites > 0 {
            info!(
                "Purged {} orphaned snippets and {} orphaned file favorites",
                orphaned_snippets, orphaned_favorites
            );
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (18)", [])?;
    }

    // Migration 19: live-sync bookkeeping (`sync_outbox`, `sync_live_state`
    // and the triggers that feed them). The objects are created by
    // `apply_idempotent_schema`, which every open path runs; this records
    // when they appeared.
    if starting_version < 19 {
        apply_idempotent_schema(conn)?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (19)", [])?;
    }

    if starting_version < 20 {
        // Older indexes implicitly use ascending rowid for tied timestamps.
        let tx = conn.unchecked_transaction()?;
        let has_id: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_index_xinfo('idx_clipboard_pin_ts')
             WHERE seqno = 2 AND name = 'id' AND [desc] = 1)",
            [],
            |row| row.get(0),
        )?;
        if !has_id {
            tx.execute_batch(
                "DROP INDEX IF EXISTS idx_clipboard_pin_ts;
                 CREATE INDEX idx_clipboard_pin_ts
                 ON clipboard_history(is_pinned DESC, timestamp DESC, id DESC);",
            )?;
        }
        tx.execute("INSERT INTO schema_migrations (version) VALUES (20)", [])?;
        tx.commit()?;
    }

    // Log if this run upgraded the schema (useful for diagnosing cross-version
    // backup restores that auto-backfill data via migrations 4/9/13).
    let ending_version: i32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if ending_version > starting_version {
        info!(
            "Database schema upgraded: v{} -> v{}",
            starting_version, ending_version
        );
    }

    Ok(())
}


pub fn seed_default_settings(conn: &rusqlite::Connection) -> Result<()> {
    let defaults = vec![
        ("theme", "system"),
        ("hotkey", "Alt+C"),
        ("autostart", "true"),
        ("retention_days", "0"),
        ("max_history", "1000"),
        ("deduplicate", "true"),
        ("enable_top_snap", "true"),
        ("privacy_categories", "[]"),
    ];

    for (key, value) in defaults {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            [key, value],
        )?;
    }

    Ok(())
}

pub fn seed_default_snippets(conn: &rusqlite::Connection) -> Result<()> {
    // An explicit clear from the storage panel records itself: without this
    // guard the defaults would be seeded again on the next open (startup,
    // restore or a data-path migration all run this initializer).
    let cleared: i64 = conn
        .query_row(
            "SELECT COALESCE((SELECT value FROM settings WHERE key = 'db.snippets_cleared'), '') = 'true'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if cleared != 0 {
        return Ok(());
    }

    // Only seed for fresh installs (no existing groups)
    let group_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM snippet_groups",
        [],
        |row| row.get(0),
    )?;
    if group_count > 0 {
        return Ok(());
    }

    let now = chrono::Utc::now().timestamp_millis();

    conn.execute(
        "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES (?1, 0, ?2)",
        rusqlite::params!["ClaudeCode命令", now],
    )?;
    let group_id = conn.last_insert_rowid();

    let snippets: &[(&str, &str)] = &[
        ("启动 Claude Code", "claude"),
        ("一次性提示（执行后退出）", "claude -p \"你的提示\""),
        ("继续上次会话", "claude --continue"),
        ("选择历史会话恢复", "claude --resume"),
        ("指定模型", "claude --model opus"),
        ("JSON 输出（脚本集成）", "claude -p \"...\" --output-format json"),
        ("/help 查看帮助", "/help"),
        ("/clear 清空当前上下文", "/clear"),
        ("/compact 压缩历史省 token", "/compact"),
        ("/init 生成 CLAUDE.md", "/init"),
        ("/review 代码审查", "/review"),
        ("/cost 查看 token 消耗", "/cost"),
        ("/memory 编辑记忆文件", "/memory"),
        ("/agents 管理 subagents", "/agents"),
        ("/hooks 配置 hooks", "/hooks"),
        ("/mcp 管理 MCP servers", "/mcp"),
        ("/permissions 权限管理", "/permissions"),
        ("设置主题", "claude config set theme dark"),
        ("添加 MCP server", "claude mcp add <name>"),
    ];

    for (i, (title, content)) in snippets.iter().enumerate() {
        conn.execute(
            "INSERT INTO snippets (group_id, content, title, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![group_id, *content, *title, i as i32, now],
        )?;
    }
    info!("Seeded default ClaudeCode命令 snippet group with {} entries", snippets.len());

    // OpenCode命令 group
    conn.execute(
        "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES (?1, 1, ?2)",
        rusqlite::params!["OpenCode命令", now],
    )?;
    let oc_group_id = conn.last_insert_rowid();

    let oc_snippets: &[(&str, &str)] = &[
        ("启动 OpenCode TUI", "opencode"),
        ("非交互式运行", "opencode run \"你的提示\""),
        ("登录 provider", "opencode auth login"),
        ("列出已认证 providers", "opencode auth list"),
        ("/help 查看帮助", "/help"),
        ("/init 生成 AGENTS.md", "/init"),
        ("/new 新建会话（别名 /clear）", "/new"),
        ("/compact 压缩历史（别名 /summarize）", "/compact"),
        ("/undo 撤销上一条", "/undo"),
        ("/redo 重做", "/redo"),
        ("/models 列出可用模型", "/models"),
        ("/theme 切换主题", "/theme"),
        ("/sessions 历史会话列表", "/sessions"),
        ("/share 分享会话", "/share"),
        ("/unshare 取消分享", "/unshare"),
    ];

    for (i, (title, content)) in oc_snippets.iter().enumerate() {
        conn.execute(
            "INSERT INTO snippets (group_id, content, title, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![oc_group_id, *content, *title, i as i32, now],
        )?;
    }
    info!("Seeded default OpenCode命令 snippet group with {} entries", oc_snippets.len());

    Ok(())
}

fn has_column(conn: &rusqlite::Connection, table_name: &str, column_name: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table_name))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column_name {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    /// Open an in-memory db with the same shape init_database uses (after
    /// apply_idempotent_schema runs).
    fn fresh_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        apply_idempotent_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn apply_idempotent_schema_creates_all_tables() {
        let conn = fresh_db();

        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect();

        let expected = [
            "clipboard_history",
            "snippet_groups",
            "snippets",
            "file_groups",
            "file_favorites",
            "settings",
            "saved_tags",
            "entry_tags",
            "sync_device",
            "sync_upload_state",
            "sync_tombstones",
            "sync_applied_ops",
            "clip_fts",
            "clip_fts_data",    // auto-created by fts5
            "clip_fts_idx",     // auto-created by fts5
            "clip_fts_config",  // auto-created by fts5
            "clip_fts_docsize", // auto-created by fts5
        ];
        for name in expected {
            assert!(
                tables.iter().any(|t| t == name),
                "missing table: {} (have: {:?})",
                name,
                tables
            );
        }
    }

    #[test]
    fn apply_idempotent_schema_creates_fts_triggers() {
        let conn = fresh_db();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name LIKE 'clip_fts_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 3, "expected 3 FTS triggers (insert/delete/update)");
    }

    #[test]
    fn apply_idempotent_schema_creates_all_indexes() {
        let conn = fresh_db();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type='index' AND name LIKE 'idx_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            count >= 8,
            "expected at least 8 idx_* indexes, got {}",
            count
        );
    }

    #[test]
    fn apply_idempotent_schema_seeds_sync_singletons() {
        let conn = fresh_db();
        let device_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_device WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(device_count, 1);
        let upload_state_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_upload_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(upload_state_count, 1);
    }

    #[test]
    fn apply_idempotent_schema_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        apply_idempotent_schema(&conn).unwrap();
        // Second invocation must not error
        apply_idempotent_schema(&conn).unwrap();
    }

    #[test]
    fn initialize_db_after_open_seeds_defaults_on_fresh_db() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();

        // settings defaults
        let theme: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'theme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(theme, "system");

        // saved_tags defaults (migration 3 ran on fresh db)
        let sensitive: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM saved_tags WHERE name = 'sensitive'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sensitive, 1);

        // snippet groups seeded
        let group_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippet_groups", [], |r| r.get(0))
            .unwrap();
        assert!(group_count >= 2, "expected default snippet groups");
    }

    #[test]
    fn initialize_db_after_open_self_heals_dropped_table() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();

        // Simulate corruption: drop a critical table
        conn.execute("DROP TABLE saved_tags", []).unwrap();

        // Re-running init must recreate the table (via apply_idempotent_schema)
        initialize_db_after_open(&conn).unwrap();

        // Table exists again; query should succeed and return 0 rows
        // (default tag insertion is version-gated in migration 3, so it
        // does NOT re-run — preserving user deletions).
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM saved_tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn saved_tags_deletions_persist_across_reinit() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();

        // User deletes both system tags
        conn.execute("DELETE FROM saved_tags", []).unwrap();
        let after_delete: i64 = conn
            .query_row("SELECT COUNT(*) FROM saved_tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after_delete, 0);

        // Re-init (simulates next boot) — must NOT resurrect defaults
        initialize_db_after_open(&conn).unwrap();
        let after_reinit: i64 = conn
            .query_row("SELECT COUNT(*) FROM saved_tags", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after_reinit, 0, "deleted tags must stay deleted");
    }

    #[test]
    fn run_migrations_logs_upgrade_when_version_changes() {
        // Indirectly verified: a fresh db starts at v0, after run_migrations
        // the schema_migrations table records every version up to the head.
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        let max_version: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(max_version, LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn migration_17_scopes_fts_rebuild_and_indexes_sort_order() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        // An unconditional AFTER UPDATE trigger re-tokenized the row on every
        // use_count / timestamp bump, i.e. on every paste.
        let trigger_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'clip_fts_update'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            trigger_sql.contains("WHEN"),
            "clip_fts_update must skip unrelated UPDATEs, got: {}",
            trigger_sql
        );

        let index_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_clipboard_pin_ts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index_count, 1);

        // The list ordering should be served by that index rather than a scan
        // plus a temp B-tree sort.
        let plan: String = conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT id FROM clipboard_history \
                 ORDER BY is_pinned DESC, timestamp DESC, id DESC LIMIT 50",
                [],
                |r| r.get::<_, String>(3),
            )
            .unwrap();
        assert!(
            !plan.contains("TEMP B-TREE"),
            "list ordering still sorts in a temp B-tree: {}",
            plan
        );
    }

    #[test]
    fn migration_20_upgrades_legacy_ordering_once() {
        let conn = fresh_db();
        run_migrations(&conn).unwrap();
        conn.execute_batch(
            "DELETE FROM schema_migrations WHERE version = 20;
             DROP INDEX idx_clipboard_pin_ts;
             CREATE INDEX idx_clipboard_pin_ts ON clipboard_history(is_pinned DESC, timestamp DESC);",
        ).unwrap();
        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();
        let mut plan = conn.prepare(
            "EXPLAIN QUERY PLAN SELECT id FROM clipboard_history
             ORDER BY is_pinned DESC, timestamp DESC, id DESC LIMIT 50 OFFSET 50000",
        ).unwrap();
        let steps = plan.query_map([], |r| r.get::<_, String>(3)).unwrap()
            .collect::<Result<Vec<_>>>().unwrap();
        assert!(steps.iter().any(|s| s.contains("idx_clipboard_pin_ts")));
        assert!(steps.iter().all(|s| !s.contains("TEMP B-TREE")));
    }

    #[test]
    fn migration_15_changes_retention_3_to_0() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        seed_default_settings(&conn).unwrap();

        // Simulate an old user whose DB had retention_days=3 (the pre-v0.1.12 default)
        conn.execute(
            "UPDATE settings SET value = '3' WHERE key = 'retention_days'",
            [],
        ).unwrap();
        // Roll back to version 14 to simulate an old DB (must clear all
        // versions >14 so starting_version resolves to 14 on re-run)
        conn.execute(
            "DELETE FROM schema_migrations WHERE version >= 15",
            [],
        ).unwrap();

        // Re-run migrations — migration 15 should reset it to 0
        run_migrations(&conn).unwrap();

        let value: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'retention_days'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "0", "retention_days=3 should be migrated to 0");
    }

    #[test]
    fn migration_15_preserves_user_set_retention() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        seed_default_settings(&conn).unwrap();

        // User explicitly set retention_days to 7 (not the old default 3)
        conn.execute(
            "UPDATE settings SET value = '7' WHERE key = 'retention_days'",
            [],
        ).unwrap();

        run_migrations(&conn).unwrap();

        let value: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'retention_days'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "7", "user-set retention_days must not be migrated");
    }

    #[test]
    fn migration_15_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        seed_default_settings(&conn).unwrap();

        // Run migrations multiple times — should not error, not duplicate rows
        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 15",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "migration 15 should only be recorded once");
    }

    #[test]
    fn migration_16_adds_failed_seqs_column() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        // Column should exist
        let cols: Vec<String> = conn
            .prepare("PRAGMA table_info(sync_upload_state)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert!(cols.contains(&"failed_seqs".to_string()), "failed_seqs column missing");
        assert!(cols.contains(&"poisoned_seqs".to_string()), "poisoned_seqs column missing");
    }

    #[test]
    fn migration_16_failed_seqs_defaults_to_empty_array() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        let value: String = conn
            .query_row(
                "SELECT failed_seqs FROM sync_upload_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "[]");
    }

    #[test]
    fn migration_16_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();  // second run should not error

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = 16",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
    #[test]
    fn foreign_keys_pragma_is_on_after_open() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        let on: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(on, 1, "ON DELETE CASCADE needs the pragma to be on");
    }

    #[test]
    fn deleting_a_group_cascades_its_children() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        conn.execute(
            "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES ('g', 0, 0)",
            [],
        )
        .unwrap();
        let group_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO snippets (group_id, content, title, sort_order, created_at)
             VALUES (?1, 'c', 't', 0, 0)",
            params![group_id],
        )
        .unwrap();

        conn.execute("DELETE FROM snippet_groups WHERE id = ?1", params![group_id])
            .unwrap();

        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "snippets must cascade with their group");
    }

    /// Regression: `delete_snippet_group` / `delete_file_group` only delete the
    /// parent row, so with the pragma missing they left orphans behind for good.
    #[test]
    fn migration_18_removes_orphaned_children() {
        let conn = Connection::open_in_memory().unwrap();
        apply_idempotent_schema(&conn).unwrap();

        // Reproduce the broken state: enforcement off, children without parents.
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute(
            "INSERT INTO snippets (group_id, content, title, sort_order, created_at)
             VALUES (999, 'orphan', '', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_favorites (group_id, path, name, is_folder, sort_order, created_at)
             VALUES (999, 'C:\\x', 'x', 0, 0, 0)",
            [],
        )
        .unwrap();

        run_migrations(&conn).unwrap();

        let snippets: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))
            .unwrap();
        let favorites: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_favorites", [], |r| r.get(0))
            .unwrap();
        assert_eq!(snippets, 0, "orphaned snippets must be purged");
        assert_eq!(favorites, 0, "orphaned file favorites must be purged");
    }


    // ── Live-sync outbox triggers ───────────────────────────

    fn outbox(conn: &Connection) -> Vec<(i64, String, i64)> {
        let mut stmt = conn
            .prepare("SELECT content_hash, kind, ver FROM sync_outbox ORDER BY content_hash")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    fn insert_entry(conn: &Connection, hash: i64) {
        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, content_hash, preview, timestamp)
             VALUES (?1, 'text', ?2, ?1, 1)",
            params![format!("entry {hash}"), hash],
        )
        .unwrap();
    }

    fn enable_live_sync(conn: &Connection) {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('db.live_sync_enabled', 'true')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn outbox_stays_empty_until_live_sync_is_enabled() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();

        insert_entry(&conn, 1);
        conn.execute("UPDATE clipboard_history SET is_pinned = 1", [])
            .unwrap();
        conn.execute("DELETE FROM clipboard_history", []).unwrap();

        assert!(
            outbox(&conn).is_empty(),
            "a local-only install must never queue anything"
        );
    }

    #[test]
    fn outbox_records_every_kind_of_change_once_enabled() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();
        enable_live_sync(&conn);

        insert_entry(&conn, 7);
        assert_eq!(outbox(&conn), vec![(7, "upsert".to_string(), 1)]);

        // Device-local bookkeeping is not a change.
        conn.execute(
            "UPDATE clipboard_history SET use_count = use_count + 1, timestamp = 2",
            [],
        )
        .unwrap();
        assert_eq!(outbox(&conn), vec![(7, "upsert".to_string(), 1)]);

        // An empty queue is what a completed flush leaves behind.
        conn.execute("DELETE FROM sync_outbox", []).unwrap();

        conn.execute("UPDATE clipboard_history SET is_pinned = 1", [])
            .unwrap();
        assert_eq!(outbox(&conn), vec![(7, "pin".to_string(), 1)]);

        // A pin folds into a pending full update, never the other way round.
        conn.execute(
            "UPDATE clipboard_history SET tags = '[\"work\"]'",
            [],
        )
        .unwrap();
        assert_eq!(outbox(&conn), vec![(7, "upsert".to_string(), 2)]);
        conn.execute("UPDATE clipboard_history SET is_pinned = 0", [])
            .unwrap();
        assert_eq!(outbox(&conn), vec![(7, "upsert".to_string(), 3)]);

        conn.execute("DELETE FROM clipboard_history", []).unwrap();
        assert_eq!(outbox(&conn), vec![(7, "delete".to_string(), 4)]);
    }

    #[test]
    fn outbox_is_silent_while_the_echo_gate_is_closed() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();
        enable_live_sync(&conn);
        conn.execute("UPDATE sync_live_state SET apply_depth = 1", [])
            .unwrap();

        insert_entry(&conn, 1);
        conn.execute("UPDATE clipboard_history SET is_pinned = 1", [])
            .unwrap();
        conn.execute("DELETE FROM clipboard_history", []).unwrap();

        assert!(
            outbox(&conn).is_empty(),
            "remote data must not come back as an echo"
        );

        // The gate rolls back with the transaction it was opened in, so a
        // failed apply cannot leave the queue switched off for good.
        conn.execute("BEGIN", []).unwrap();
        conn.execute(
            "UPDATE sync_live_state SET apply_depth = apply_depth + 1",
            [],
        )
        .unwrap();
        conn.execute("ROLLBACK", []).unwrap();
        let depth: i64 = conn
            .query_row(
                "SELECT apply_depth FROM sync_live_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(depth, 1);
    }

    #[test]
    fn outbox_ignores_entries_without_a_hash_and_a_disabled_flag() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();
        enable_live_sync(&conn);

        insert_entry(&conn, 0);
        assert!(outbox(&conn).is_empty(), "a zero hash is no identity");

        // Turning live sync off stops the queue; it does not drain it.
        conn.execute(
            "UPDATE settings SET value = 'false' WHERE key = 'db.live_sync_enabled'",
            [],
        )
        .unwrap();
        insert_entry(&conn, 2);
        assert!(outbox(&conn).is_empty());
    }

    #[test]
    fn explicit_snippet_clear_is_not_reseeded_on_the_next_open() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_db_after_open(&conn).unwrap();
        let seeded: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))
            .unwrap();
        assert!(seeded > 0, "fresh installs keep their default snippets");

        // What `clear_all_snippets` leaves behind: empty tables plus the flag.
        conn.execute("DELETE FROM snippets", []).unwrap();
        conn.execute("DELETE FROM snippet_groups", []).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO settings(key, value) VALUES ('db.snippets_cleared', 'true')",
            [],
        )
        .unwrap();

        initialize_db_after_open(&conn).unwrap();
        let groups: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippet_groups", [], |r| r.get(0))
            .unwrap();
        let snippets: i64 = conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))
            .unwrap();
        assert_eq!((groups, snippets), (0, 0), "an explicit clear must survive reopen");
    }
}
