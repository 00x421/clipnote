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
        color TEXT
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
        last_incremental_ts INTEGER NOT NULL DEFAULT 0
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

    CREATE TRIGGER IF NOT EXISTS clip_fts_update AFTER UPDATE ON clipboard_history BEGIN
        INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags, rich_content)
            VALUES('delete', old.id, old.content, old.preview, old.tags, COALESCE(old.rich_content, ''));
        INSERT INTO clip_fts(rowid, content, preview, tags, rich_content)
            VALUES (new.id, new.content, new.preview, new.tags, COALESCE(new.rich_content, ''));
    END;

    -- ── Indexes ──────────────────────────────────────────────
    CREATE INDEX IF NOT EXISTS idx_clipboard_timestamp ON clipboard_history(timestamp DESC);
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
"#;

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

pub fn run_migrations(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        )",
        [],
    )?;

    let current_version: i32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // Migration 1: Initial baseline — all core tables
    if current_version < 1 {
        conn.execute_batch(
            "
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
                use_count INTEGER NOT NULL DEFAULT 0
            );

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

            CREATE INDEX IF NOT EXISTS idx_clipboard_timestamp ON clipboard_history(timestamp DESC);
            CREATE INDEX IF NOT EXISTS idx_clipboard_hash ON clipboard_history(content_hash);
            CREATE INDEX IF NOT EXISTS idx_clipboard_type ON clipboard_history(content_type);
            CREATE INDEX IF NOT EXISTS idx_clipboard_app ON clipboard_history(source_app);
            CREATE INDEX IF NOT EXISTS idx_snippets_group ON snippets(group_id);
            CREATE INDEX IF NOT EXISTS idx_files_group ON file_favorites(group_id);

            CREATE VIRTUAL TABLE IF NOT EXISTS clip_fts USING fts5(
                content, preview, tags,
                content='clipboard_history',
                content_rowid='id',
                tokenize='trigram'
            );

            CREATE TRIGGER IF NOT EXISTS clip_fts_insert AFTER INSERT ON clipboard_history BEGIN
                INSERT INTO clip_fts(rowid, content, preview, tags) VALUES (new.id, new.content, new.preview, new.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS clip_fts_delete AFTER DELETE ON clipboard_history BEGIN
                INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags) VALUES('delete', old.id, old.content, old.preview, old.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS clip_fts_update AFTER UPDATE ON clipboard_history BEGIN
                INSERT INTO clip_fts(clip_fts, rowid, content, preview, tags) VALUES('delete', old.id, old.content, old.preview, old.tags);
                INSERT INTO clip_fts(rowid, content, preview, tags) VALUES (new.id, new.content, new.preview, new.tags);
            END;
            ",
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
    }

    // Migration 2: Add rich_content, is_sensitive, html_content columns
    if current_version < 2 {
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

    // Migration 3: Tag management tables (saved_tags + entry_tags)
    if current_version < 3 {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS saved_tags (
                name TEXT PRIMARY KEY,
                color TEXT
            );

            CREATE TABLE IF NOT EXISTS entry_tags (
                entry_id INTEGER NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (entry_id, tag)
            );

            CREATE INDEX IF NOT EXISTS idx_entry_tags_tag ON entry_tags (tag);
            CREATE INDEX IF NOT EXISTS idx_entry_tags_entry ON entry_tags (entry_id);
            ",
        )?;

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
    if current_version < 4 {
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
    if current_version < 5 {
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
    if current_version < 6 {
        if !has_column(conn, "clipboard_history", "html_content")? {
            conn.execute(
                "ALTER TABLE clipboard_history ADD COLUMN html_content TEXT",
                [],
            )?;
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (6)", [])?;
    }

    // Migration 7: Convert email/phone content types to text
    if current_version < 7 {
        conn.execute(
            "UPDATE clipboard_history SET content_type = 'text' WHERE content_type IN ('email', 'phone')",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (7)", [])?;
    }

    // Migration 8: Update favicon URLs from Google to Yandex
    if current_version < 8 {
        conn.execute(
            "UPDATE clipboard_history SET favicon_url = REPLACE(favicon_url, 'https://www.google.com/s2/favicons?domain=', 'https://favicon.yandex.net/favicon/v2/') WHERE favicon_url LIKE 'https://www.google.com/s2/favicons%'",
            [],
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (8)", [])?;
    }

    // Migration 9: Backfill "sensitive" tag for entries flagged is_sensitive
    if current_version < 9 {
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
    if current_version < 10 {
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

    // Migration 11: Cloud sync tables
    if current_version < 11 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sync_device (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                device_id TEXT NOT NULL,
                device_name TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            );
            INSERT OR IGNORE INTO sync_device (id, device_id, device_name, created_at) VALUES (1, '', '', 0);

            CREATE TABLE IF NOT EXISTS sync_upload_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                last_uploaded_id INTEGER NOT NULL DEFAULT 0,
                last_op_seq INTEGER NOT NULL DEFAULT 0,
                last_full_sync_ts INTEGER NOT NULL DEFAULT 0,
                last_incremental_ts INTEGER NOT NULL DEFAULT 0
            );
            INSERT OR IGNORE INTO sync_upload_state (id) VALUES (1);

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
            );",
        )?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (11)", [])?;
    }

    // Migration 12: Rebuild FTS to include rich_content for OCR text search
    if current_version < 12 {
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
    if current_version < 13 {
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

    Ok(())
}

/// Self-heal: ensure critical tables exist regardless of schema_migrations state.
///
/// `run_migrations` is version-gated (`if current_version < N`), so once a
/// version is recorded it never re-runs. If a database lands in an inconsistent
/// state — e.g. restored from a backup whose schema_migrations says v3+ but
/// whose actual tables are missing — the migration system cannot recover it.
/// This function unconditionally recreates any missing table with IF NOT EXISTS,
/// making it safe to call on every startup and after every restore.
pub fn ensure_schema_intact(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        "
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
            color TEXT
        );

        CREATE TABLE IF NOT EXISTS entry_tags (
            entry_id INTEGER NOT NULL,
            tag TEXT NOT NULL,
            PRIMARY KEY (entry_id, tag)
        );

        CREATE INDEX IF NOT EXISTS idx_entry_tags_tag ON entry_tags (tag);
        CREATE INDEX IF NOT EXISTS idx_entry_tags_entry ON entry_tags (entry_id);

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
            last_incremental_ts INTEGER NOT NULL DEFAULT 0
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
        ",
    )?;

    let _ = conn.execute(
        "INSERT OR IGNORE INTO saved_tags (name) VALUES ('sensitive')",
        [],
    );
    let _ = conn.execute(
        "INSERT OR IGNORE INTO saved_tags (name) VALUES ('密码')",
        [],
    );

    Ok(())
}

pub fn seed_default_settings(conn: &rusqlite::Connection) -> Result<()> {
    let defaults = vec![
        ("theme", "system"),
        ("hotkey", "Alt+C"),
        ("autostart", "true"),
        ("retention_days", "3"),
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
