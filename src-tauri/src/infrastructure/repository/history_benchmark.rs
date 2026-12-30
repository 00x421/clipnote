// SPDX-License-Identifier: GPL-3.0-or-later
// Included in clipboard_repo::tests to exercise the production query and mapping paths.
#[test]
#[ignore = "manual benchmark: seeds 100k synthetic records"]
fn history_baseline() {
    use std::time::Instant;

    let (repo, _, db) = setup();
    let mut previous = 0;
    for size in [1_000, 10_000, 50_000, 100_000] {
        {
            let mut conn = db.lock().unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute(
                "WITH RECURSIVE rows(i) AS (
                    SELECT ?1 + 1 UNION ALL SELECT i + 1 FROM rows WHERE i < ?2
                 )
                 INSERT INTO clipboard_history
                    (content, content_type, source_app, timestamp, preview, content_hash,
                     tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 SELECT CASE WHEN i % 10 = 0 THEN 'attachments/' || i || '.png'
                             WHEN i % 10 = 1 THEN '剪贴板测试 ' || i
                             WHEN i % 10 = 2 THEN hex(zeroblob(512)) || i
                             ELSE 'ordinary note ' || i END,
                        CASE WHEN i % 10 = 0 THEN 'image' ELSE 'text' END,
                        'fixture', i, 'preview ' || i, i,
                        CASE WHEN i % 7 = 0 THEN '[\"work\"]' ELSE '[]' END,
                        i % 101 = 0, 1, '', 0, i FROM rows",
                params![previous, size],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        previous = size;
        for (name, query, expected) in [
            ("page", "", 50),
            ("deep", "", 50),
            ("fts", "剪贴板", (size / 10).min(200)),
            ("short", "剪贴", (size / 10).min(200)),
            ("miss", "无此记录", 0),
        ] {
            let mut samples = Vec::new();
            for iteration in 0..33 {
                let start = Instant::now();
                let rows = if query.is_empty() {
                    repo.get_history(
                        50,
                        if name == "deep" { size - 50 } else { 0 },
                        None,
                        None,
                        false,
                    )
                } else {
                    repo.search_history(query, 200, None, None)
                }
                .unwrap();
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                assert_eq!(rows.len(), expected as usize);
                if iteration >= 3 {
                    samples.push(ms);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{size} {name} median={:.3}ms p95={:.3}ms",
                (samples[14] + samples[15]) / 2.0,
                samples[28]
            );
        }
    }
}

#[test]
fn burst_writes_keep_stable_page_and_search_order() {
    let (repo, _, db) = setup();
    let mut ids = Vec::new();
    for i in 0..1000 {
        let request = make_request(&format!("burst record {i}"), "text");
        let id = repo.add_clipboard(&request).unwrap();
        assert_eq!(repo.add_clipboard(&request).unwrap(), id);
        ids.push(id);
    }
    // Reproduce a clock tick shared by multiple writes deterministically.
    db.lock()
        .unwrap()
        .execute("UPDATE clipboard_history SET timestamp = 123", [])
        .unwrap();
    ids.reverse();
    for offset in (0..1000).step_by(50) {
        let page = repo.get_history(50, offset, None, None, false).unwrap();
        let start = offset as usize;
        assert_eq!(
            page.iter().map(|r| r.id).collect::<Vec<_>>(),
            ids[start..start + 50]
        );
    }
    assert!(repo
        .get_history(50, 1000, None, None, false)
        .unwrap()
        .is_empty());
    for query in ["burst", "bu"] {
        let hits = repo.search_history(query, 200, None, None).unwrap();
        assert_eq!(hits.iter().map(|r| r.id).collect::<Vec<_>>(), ids[..200]);
    }
}
