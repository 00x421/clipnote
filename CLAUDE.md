# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
npm run dev          # Frontend dev server (localhost:1420)
npm run tauri dev     # Full Tauri app (frontend + Rust backend)
npm run build         # Frontend production build
npm run tauri build   # Full app production build
npx tsc --noEmit      # TypeScript type check
cargo check --manifest-path src-tauri/Cargo.toml  # Rust type check
```

No test framework is set up. Verify with `tsc --noEmit` and `cargo check`.

## Architecture

ClipNote (剪记) is a local clipboard manager built with **Tauri 2 + React 19 + TypeScript + Rust**. The UI is in Chinese.

### Frontend (`src/`)

- **State**: `src/store/AppContext.tsx` — single context + reducer. All shared state flows through `useReducer`.
- **API layer**: `src/hooks/useApi.ts` — wraps all Tauri `invoke()` calls. All backend calls go through this file.
- **Actions**: `src/hooks/useClipboardActions.ts` — business logic (copy, paste, pin, delete) that calls API then dispatches state updates.
- **Routing**: Tab-based (`activeTab` state) — history / snippets / files / tags / settings. Rendered in `App.tsx` via `renderContent()`.
- **Virtual scroll**: `react-virtuoso` for both main list and snap panel.
- **Keyboard nav**: `src/hooks/useKeyboardNavigation.ts` for main window. SnapPanel has its own inline handler.

### Backend (`src-tauri/src/`)

DDD-style layout:
- **`commands/`** — Tauri `#[tauri::command]` handlers (thin, delegate to services/repos)
- **`services/`** — Business logic. `clipboard_listener.rs` monitors `WM_CLIPBOARDUPDATE`, feeds into `pipeline/` (discovery → transform → validation → persistence → distribution)
- **`infrastructure/repository/`** — SQLite via `rusqlite`. `clipboard_repo.rs`, `settings_repo.rs`, `tag_repo.rs`
- **`domain/models.rs`** — Shared types (`ClipboardEntry`, `Settings`)

### Data flow

1. Clipboard change → Win32 event → `pipeline::process_clipboard_change()` → SQLite → Tauri event → React state
2. User action → `useClipboardActions` → `api.*()` → Tauri command → Rust handler → SQLite → state dispatch

### CSS (`src/styles/`)

Design token system in `tokens.css` (`:root` + `.dark`). Glass themes (mica/acrylic) in `glass-theme.css` toggled via `data-style` attribute. Component styles in `components.css`. Snap mode in `snap-mode.css`.

### Key patterns

- `filteredHistory` in `App.tsx` — sorted with pinned items first, drives both `ClipboardList` and `useKeyboardNavigation`
- `groupEntries()` in `src/utils/groupEntries.ts` — splits items into sections (置顶/今天/更早) for Virtuoso rendering
- Settings are debounced 200ms before persisting to backend
- Window is borderless (`decorations: false`, `transparent: true`) with custom titlebar

## Commit style

Chinese user. Commit messages in English, concise. The user is the sole author — do not add `Co-Authored-By` lines. Ask before pushing to remote.
