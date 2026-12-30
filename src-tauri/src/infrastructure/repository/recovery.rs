// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::path::{Path, PathBuf};

pub fn merge(
    target: &Path,
    sources: &[PathBuf],
    expected: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open_with_flags(
        target,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_URI,
    )?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         PRAGMA temp_store=MEMORY;
         CREATE TEMP TABLE candidates AS SELECT * FROM main.clipboard_history WHERE 0;
         CREATE UNIQUE INDEX temp.recovery_hash ON candidates(content_hash);",
    )?;
    // Stage only untagged, non-sensitive rows. Images require a separate
    // attachment recovery. Copy stored fields verbatim, never decrypt/export.
    for path in sources {
        let mut uri = url::Url::from_file_path(path.canonicalize()?).map_err(|_| "bad path")?;
        uri.set_query(Some("mode=ro"));
        db.execute("ATTACH DATABASE ? AS old", [uri.as_str()])?;
        db.execute_batch(
            "INSERT OR IGNORE INTO candidates
             SELECT * FROM old.clipboard_history
             WHERE content_hash <> 0 AND content_type <> 'image'
               AND is_sensitive=0 AND tags='[]' AND is_pinned=0
             ORDER BY timestamp DESC, id DESC;",
        )?;
        db.execute_batch("DETACH DATABASE old")?;
    }

    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TEMP TABLE before_queue AS SELECT * FROM main.sync_outbox;
         DELETE FROM candidates AS s WHERE EXISTS (
            SELECT 1 FROM main.clipboard_history h WHERE h.content_hash=s.content_hash
            OR (h.content_type=s.content_type AND h.content=s.content)
         ) OR EXISTS (SELECT 1 FROM main.sync_tombstones t WHERE t.content_hash=s.content_hash);",
    )?;
    let n: usize = tx.query_row("SELECT count(*) FROM candidates", [], |r| r.get(0))?;
    if n != expected {
        return Err(format!("expected {expected}, found {n}; no changes committed").into());
    }
    // Original ids are intentional. A collision aborts instead of overwriting
    // a newer record. Zero hashes stay outside live inventory and the outbox.
    let inserted = tx.execute(
        r#"INSERT INTO main.clipboard_history
           (id,content,content_type,source_app,timestamp,preview,content_hash,tags,
            is_pinned,use_count,rich_content,is_sensitive,html_content,link_title,favicon_url,created_at)
           SELECT id,content,content_type,source_app,timestamp,preview,0,'["本地恢复"]',
                  is_pinned,use_count,rich_content,is_sensitive,html_content,link_title,favicon_url,created_at
           FROM candidates"#,
        [],
    )?;
    let tagged = tx.execute(
        "INSERT INTO main.entry_tags(entry_id,tag) SELECT id,'本地恢复' FROM candidates",
        [],
    )?;
    let changed: bool = tx.query_row(
        "SELECT EXISTS(SELECT * FROM sync_outbox EXCEPT SELECT * FROM before_queue)
             OR EXISTS(SELECT * FROM before_queue EXCEPT SELECT * FROM sync_outbox)",
        [],
        |r| r.get(0),
    )?;
    if changed || inserted != n || tagged != n {
        return Err("sync or row invariant failed; rolling back".into());
    }
    tx.execute(
        "INSERT INTO clip_fts(clip_fts,rank) VALUES('integrity-check',1)",
        [],
    )?;
    tx.commit()?;
    println!("inserted={inserted} tagged={tagged} queue_unchanged=true");
    Ok(())
}
