# AGENTS.md

This file provides guidance to Codex (Codex.ai/code) when working with code in this repository.

## Commands

```bash
npm run dev          # Frontend dev server (localhost:1420)
npm run tauri dev     # Full Tauri app (frontend + Rust backend)
npm run build         # Frontend production build (tsc && vite build)
npm run tauri build   # Full app production build
npx tsc --noEmit      # TypeScript type check
cargo check --manifest-path src-tauri/Cargo.toml  # Rust type check
npm test              # Frontend unit tests (vitest run)
cargo test --lib --manifest-path src-tauri/Cargo.toml  # Rust unit tests
```

Tests exist, but only for pure logic: `src/**/__tests__/*.test.ts` (utils, reducer, clipboard helpers) and inline `#[cfg(test)] mod tests` blocks in Rust modules (repos, models, sensitive detector, pipeline). There are no component or end-to-end tests. After a change run `npx tsc --noEmit` + `cargo check`, plus `npm test` / `cargo test --lib` when the touched logic is covered.

Release: keep `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` versions in sync, then `npm run publish -- "notes"` (see `scripts/publish.mjs`; requires signing keys in `.env`).

## Architecture

ClipNote (剪记) is a local-first Windows clipboard manager built with **Tauri 2 + React 19 + TypeScript + Rust**. The UI is in Chinese. All data lives in local SQLite; the only network paths are user-configured WebDAV (sync + backup), an optional self-hosted live sync server, and link-title fetching.

### Frontend (`src/`)

- **State**: `src/store/AppContext.tsx` — single context + reducer. All shared state flows through `useReducer`.
- **API layer**: `src/hooks/useApi.ts` — wraps every Tauri `invoke()` call. All backend calls go through this file; it also maps command names to Chinese error labels via `CMD_LABELS` and broadcasts failures as an `app-error` window event.
- **Actions**: `src/hooks/useClipboardActions.ts` — business logic (copy, paste, pin, delete) that calls API then dispatches state updates. Copy dispatches by content type (`set_clipboard_image` / `set_clipboard_files` / `set_clipboard_html` / `set_clipboard_content`); paste goes through `paste_content`.
- **Data hooks**: `useDataLayer` (first-paint orchestration + Tauri event subscriptions), `useHistoryFetch` (the only pagination authority: offset/hasMore refs + a request-sequence guard that drops stale responses), `useHistoryView` (view state, selection, focus), `useSearch` (server-side search, 300ms debounce). Search results are never paginated.
- **Routing**: Tab-based (`activeTab` state) — history / snippets / files / tags / settings. Rendered via `ContentRouter.tsx`.
- **Virtual scroll**: `react-virtuoso` for both main list and snap panel. `ClipboardList` passes a `useCallback`-stable `itemContent`, so keep per-row callbacks id-scoped (not inline arrows) or every visible row re-renders.
- **Keyboard nav**: `src/hooks/useKeyboardNavigation.ts` for the main window (↑/↓, Enter, Delete, Esc, Ctrl+A, Alt+1–9, Ctrl+F and `/` for search). SnapPanel has its own inline handler.

### Backend (`src-tauri/src/`)

DDD-style layout:
- **`commands/`** — Tauri `#[tauri::command]` handlers (thin, delegate to services/repos). All are registered in one `generate_handler!` list in `lib.rs`.
- **`services/`** — Business logic: `clipboard_listener.rs` (Win32 listener), `pipeline/` (discovery → transform → validation → persistence → distribution), `cloud_sync.rs`, `webdav.rs`, `live_sync/` (`outbox` → `session` → `apply`), `backup.rs`, `sensitive_detector.rs`, `sensitive_align.rs`, `window_tracker.rs`, `top_snap.rs`, `edge_watcher.rs`, `paste_queue.rs`, `ocr.rs`, `tray.rs`.
- **`infrastructure/repository/`** — SQLite via `rusqlite`: `clipboard_repo.rs`, `settings_repo.rs`, `tag_repo.rs`, `migrations.rs`.
- **`domain/models.rs`** — Shared types (`ClipboardEntry`, `Settings`) and domain helpers.
- **`global_state.rs`** — Cross-thread globals (privacy categories, custom patterns, excluded apps, current data dir).

`AppState` holds **two SQLite connections**: writable `db` and read-only `read_db` (WAL makes concurrent reads lock-free). Use `read_db` for queries.

### Data flow

1. Clipboard change → `WM_CLIPBOARDUPDATE` → listener thread → `pipeline::process_clipboard_change()` → SQLite → `clipboard-change` Tauri event → React state.
2. User action → `useClipboardActions` → `api.*()` → Tauri command → Rust handler → SQLite → state dispatch.

### Privacy and encryption

- `sensitive_detector.rs` classifies 12 categories (private key, API key, key/value, credit card, email, phone, landline, CN ID, IPv4, password-like, custom regex) by short-circuiting over the enabled categories.
- Flagged entries are encrypted with Windows DPAPI (`infrastructure/encryption.rs`), stored as `dpapi:<base64>`. For sensitive history writes, propagate `encryption::protect` errors and abort the write. Versions through 0.2.1 may have left plaintext in existing databases and backups.
- **Invariant**: encryption covers `content`, `preview`, `html_content` and `rich_content`. Every read path must decrypt (use `ClipboardRepo::parse_row`/`row_to_entry`, or `encryption::maybe_decrypt`), and every write of those fields must go through the repository (`encrypt_entry_with_conn`, `set_rich_content`, …) — never a raw `UPDATE` from a command.
- `sensitive_align.rs` is a one-shot background pass that fixes entries whose encryption state drifted; it stores its completion marker via `settings_repo.set_internal("db.*")`, which is outside the frontend `VALID_KEYS` whitelist.

### Database

`migrations.rs` owns schema + migrations: `clipboard_history`, `entry_tags` / `saved_tags`, `snippet_groups`/`snippets`, `file_groups`/`file_favorites`, `settings`, plus sync tables (`sync_device`, `sync_upload_state`, `sync_tombstones`, `sync_applied_ops`) and the `clip_fts` FTS5 index (trigram) kept in sync by triggers.

Data lives in `%LOCALAPPDATA%\ClipNote\` (`clipnote.db`, `attachments/`, `snapshots/`); a `datapath.txt` in that folder redirects it (read at startup, target must already exist).

### Cloud sync

Incremental, server-logic-free WebDAV sync. Each device has a uuid v4 `device_id`; uploads are written as `devices/<id>/ops/<seq:08>.json` (≤200 entries per op) with the seq taken from `sync_upload_state.last_op_seq`. Download applies remote ops idempotently using `sync_applied_ops` as a per-device cursor. Deletes propagate as tombstones matched by `content_hash` (pinned entries are never deleted remotely). Images travel as `blobs/<hash[0..2]>/<hash>.blob`. A periodic `full.json` re-aligns settings (whitelist), tags, snippets and file favorites. The loop runs on its own thread (default 120s incremental / 3600s full).

**Sensitive entries are never uploaded** — they stay local-only until end-to-end encrypted sync ships. The upload loop skips them (the upload cursor still advances past them), and `is_sensitive` rows arriving from older peers are re-encrypted across all four content fields on download so the stored shape matches `add_clipboard`.

### Live sync

Optional real-time transport to a self-hosted server (`sync-server/`, wire types in `sync-protocol/`; design in `docs/live-sync.md`). The server orders changes and is the arbiter; every device keeps its full local history. No server configured means no change from a purely local install.

The client never notifies the sync from a write path. Database triggers on `clipboard_history` write one row per changed entry into `sync_outbox`, so nothing can forget to; three guards keep that honest — nothing is queued while `db.live_sync_enabled` is not `'true'`, nothing while `sync_live_state.apply_depth > 0` (remote data being applied — this is the echo gate), and nothing for hash `0`. `ver` counts re-queues so an acknowledgement matched on `(hash, ver)` never drops a change made while a batch was in flight.

`outbox.rs` builds a batch from the entries' *current* state, `session.rs` owns the socket (hello → resume/snapshot → push/apply, 200 ms outbox tick, exponential backoff), `apply.rs` writes a batch in one transaction with `apply_depth` raised so the triggers stay silent. Images are separate HTTP uploads done *before* the entry that points at them, and an entry whose upload failed stays queued. `SetPinned` is a separate command from `upsert` so pinning cannot resurrect an entry the server deleted.

The two transports are mutually exclusive: `cloud_sync::start_sync_loop` refuses to run while live sync is active, because live sync owns the outbox and its own cursor. The access key is DPAPI-ciphered under `db.live_sync_key` and never reaches the frontend — only `has_key` does. CI job `sync` is the only place the server is compiled (the deployment box has no Rust toolchain) and uploads the release binary as an artifact.

### Backup

`create_backup` writes a ZIP (`manifest.json` + `clipnote.db` + `attachments/**`) after `wal_checkpoint(TRUNCATE)`. Restore swaps connections by installing an in-memory placeholder first, so the old handle is dropped before the file is replaced. `restore_from_snapshot` (VACUUM INTO snapshots taken before cleanup, last 5 kept) is the only path that rolls back on failure.

### Snap mode

`Ctrl+`` (registered at startup with graceful degradation when another app holds it) toggles the main window between `normal` / `snap` / `pill` (`useSnapMode` + `SnapPanel`). `pill` starts the edge watcher; hovering the edge emits `snap-edge-hover`. Only the **right** and **top** edges are supported: the bottom edge was removed because it shares the taskbar, which made it awkward to press against. `settings_repo` normalises a stored `snap_edge` of `bottom` (or anything else) to `right`, so no migration is needed.
`domain::window_mode` is the single answer to "who owns the main window": `Normal` / `Snap(edge)` / `Pill(edge)` / `Docked`, one atomic, plus a table of the transitions that are legal. `transition()` refuses anything the table does not list, so two modules can no longer both believe they own the window — `top_snap` docks only from `Normal`, and `Docked -> Snap` is deliberately absent (entering snap stands the dock down first). The mode is set *before* the first window move and rolled back by a guard when a move fails, which is what two separate hand-written flags used to do.
`snap_enter` composites the window at alpha 0 until the frontend calls `snap_reveal` two frames later (with a 700 ms watchdog). Any path that shows the window outside `snap_enter` must go through `commands::snap::reveal_main_window` — the tray and the window hotkey both do — because a collapse inside that window cancels the watchdog and would otherwise leave alpha at 0 forever. That helper lifts the gate, emits `show-main-window` so the frontend leaves snap mode, and only then shows the window: a collapsed panel is all `display: none`, and it is still always-on-top with hit testing on, so a plain `show()` presented an invisible strip that swallowed clicks meant for the desktop underneath.

### CSS (`src/styles/`)

Design token system in `tokens.css` (`:root` + `.dark`). Glass themes (mica/acrylic) in `glass-theme.css` toggled via `data-style` attribute, with runtime fallback Mica → Acrylic → Blur. Component styles in `components.css`, layout in `layout.css`, snap mode in `snap-mode.css`. The snap panel reads `--g-snap-panel` rather than `--g-panel`: it is pinned to a desktop edge with nothing behind it to give contrast, and acrylic's ~42 % panel over near-transparent cards let wallpaper and desktop icons read through. `--g-snap-panel` keeps its own floor while still following the `surface_opacity` slider.

### Key patterns

- `filteredHistory` in `App.tsx` — sorted with pinned items first, drives both `ClipboardList` and `useKeyboardNavigation`
- `groupEntries()` in `src/utils/groupEntries.ts` — splits items into sections (置顶/今天/更早) for Virtuoso rendering
- Settings are debounced 200ms before persisting to backend (optimistic dispatch, rollback + refetch on failure)
- Window is borderless (`decorations: false`, `transparent: true`) with custom titlebar
- Untrusted rich text (clipboard HTML) must only render inside a sandboxed `<iframe srcDoc>` (`buildSandboxedSrcDoc`) or as an `<img src="data:image/svg+xml,…">` snapshot — never via `dangerouslySetInnerHTML` into the main document; regex sanitization alone is bypassable
- Echo prevention: `pipeline::mark_written_hash` records what we wrote, validation skips matching clipboard events
- Image entries: the visual hash is computed by the pipeline from the in-memory RGBA buffer (`save_clipboard_image` returns it) and reused by `add_clipboard` for dedup — never recompute it from the saved PNG, that re-reads and fully re-decodes the file
- `clip_fts_update` must keep its `WHEN` clause and the `idx_clipboard_pin_ts` index must stay: without them every `use_count`/`timestamp`/`is_pinned` bump re-tokenizes a row (i.e. every paste re-indexes, and every page sorts in a temp B-tree)
- WebDAV blobs are content-addressed, so the sync loop PUTs without a HEAD probe and memoizes directory creation per hash prefix

## Operating notes for agents

Two ways this repository has been diagnosed wrongly, both worth not repeating:

- **A tool hanging is not a negative result.** `--password ""` is parsed by
  PowerShell as "argument not supplied", so the CLI falls back to an interactive
  prompt and blocks. That looks identical to "this password is wrong", and a
  whole wrong conclusion was built on it. When a CLI offers an optional value,
  pass empty strings through `cmd /c` and confirm the exit code, or prove the
  claim some other way.
- **Check the doc before trusting it.** `AGENTS.md` claimed the signing key was
  not on this machine; it was, and that stale line fed the same wrong trail.
  When a conclusion contradicts the user's own memory, verify against the files
  first and say which evidence is weak.

## Commit style

Chinese user. Commit messages in English, concise. The user is the sole author — every commit must be authored and committed as `00x421 <715157670@qq.com>`; never set a different author or committer, never add `Co-Authored-By` or other tool trailers. Ask before pushing to remote.

## Release signing

`tauri.conf.json` pins an updater public key, so every release has to be signed
with the matching private key — otherwise the build stops right after bundling
with `A public key has been found, but no private key`.

- Private key: `src-tauri/.tauri/clipnote-updater.key` (gitignored). `.env` holds
  its content as `TAURI_SIGNING_PRIVATE_KEY` plus
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; neither file is committed.
- `plugins.updater.pubkey` must equal the **text** of
  `src-tauri/.tauri/clipnote-updater.key.pub` verbatim. That file already contains
  the base64 form — base64-encoding it a second time breaks verification.
- The key id is `D1BFEB22C3C4CD62` and must not change: every installed build
  pins its public key, so a release signed by any other key is rejected by them
  (verified against `ClipNote_0.1.12_x64-setup.exe.sig`, whose signature carries
 key id `62CDC4C322EBBFD1` = that id in little-endian). The private half IS on
  this machine (a backup lives in `Desktop\clipnote-key`, byte-identical), and
  it must never be regenerated.
- **The private key has an empty password.** `tauri signer generate` wrapped it
  with scrypt anyway, so the file still says `rsign encrypted secret key` — that
  header means "wrapped", not "a non-empty password is required". An empty
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` is correct and signs fine.
- A build embeds whatever pubkey `tauri.conf.json` had at compile time, so an
  installer produced while the config held the wrong key is itself unusable:
  fix the config, rebuild, then publish.
