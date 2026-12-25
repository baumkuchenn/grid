# AGENTS.md

## Status
- **Grid is now the Rust-native Iced app at the repo root.** The Flutter app was retired at the Phase 7 cutover (2026-12-25); it remains recoverable via branch `archive/flutter` (pure pre-migration tree, frozen/unsupported), git tag `flutter-final`, and history. Do not reintroduce Flutter/FRB files.
- **Branching (D24):** trunk-based — protected `main`, short-lived `feat/fix/chore/...` branches via PR, SemVer `v*` tag releases from `main` (GitHub Release + checksums), `archive/*` frozen. Policy in `CONTRIBUTING.md`; ruleset definitions in `.github/rulesets/*.json`, re-applied idempotently by `scripts/github/apply-github-settings.sh`. CI/release actions are SHA-pinned; toolchain pinned to 1.90.0 in `rust-toolchain.toml` (oldest satisfying the committed `Cargo.lock`; workspace MSRV stays 1.88).
- Layout: `crates/grid-core/` (sqlx + tokio, no UI deps; modules `connection`, `error`, `mutation`, `query`, `schema`, `sql/{identifier,filters,table_page,export,inspector,mutation}`, `storage`, `table`, `value`; ignored tests `tests/mysql_integration.rs` and `tests/keyring_integration.rs`), `crates/grid-app/` (Iced UI: `main.rs`, `theme.rs`, `app.rs`, `state/{mod,connections,settings,workspace,table,query}.rs`, `ui/{mod,connections,menu,workspace,table,query}.rs`), `assets/fonts/` (Inter + JetBrains Mono with licenses), `assets/icons/` (app icon png/icns/ico for packaging), `vendor/iced-code-editor/` (0.8.0 patch), `.github/workflows/{ci,release}.yml`.
- `plan.md` is the migration tracker (Phase 7 done). Update it when decisions/measurements change.
- Renderer: default `wgpu` via `grid-app` feature `renderer-wgpu`; `cargo build --release -p grid-app --no-default-features --features renderer-tiny-skia` builds tiny-skia. `iced-code-editor` 0.8.0 forces Iced default features, so it is patched through `[patch.crates-io]` with `iced` `default-features = false`; keep that on the vendored copy.
- Workspace `rust-version` is **1.88**. Binary name `grid-app`; bundle id `com.baumkuchenn.grid` (packager metadata in `crates/grid-app/Cargo.toml`).

## Commands
- Run: `cargo run -p grid-app`
- Test: `cargo test --workspace`
- Lint/format: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`
- Release: `cargo build --release -p grid-app`
- Package: `cargo install cargo-packager --locked` once, then `cargo build --release -p grid-app && cargo packager --release --packages grid-app --formats app,dmg` (macOS; `nsis` on Windows with NSIS installed, `deb,appimage` on Linux)
- Integration tests (both `#[ignore]`, disposable fixtures only):
  - MySQL: `GRID_TEST_MYSQL_URL='mysql://root@127.0.0.1:3306/grid_test' cargo test -p grid-core --test mysql_integration -- --ignored`
  - Keyring: `cargo test -p grid-core --test keyring_integration -- --ignored` (writes/deletes a temporary `GridTest-<pid>` entry in the real OS keyring)
- Manual checks without touching a real profile store: run with an isolated `HOME` pointing at a temp directory (macOS config is `$HOME/Library/Application Support/Grid.Grid/`).
- CI: `.github/workflows/ci.yml` (fmt/clippy/test/release-build on macOS/Windows/Linux), `.github/workflows/release.yml` (tag-triggered installer packaging; unsigned — signing secrets not configured, see workflow header).

## Conventions
- `grid-core` must not depend on UI crates; keep MySQL SQL builders pure and unit-tested; use typed `CellValue`, not `Vec<Vec<String>>`; credentials go to the OS keyring, never JSON; legacy files are import-only; blocking keyring/file I/O runs on `tokio::task::spawn_blocking`. UI never builds SQL inline; all SQL (including `SELECT VERSION()`) lives in `grid-core`.
- UI: Iced 0.14 declarative `view`/`Message`/`update`; custom Muji theme in `crates/grid-app/src/theme.rs` is the token source of truth (light theme only — dark mode deferred, plan.md D21). `GridApp` routes `Screen::{Connections, Workspace}` under a Phase 7 in-window menu bar (`ui/menu.rs`: File/Edit/View/Help + About dialog).
- Async results carry request-id/seq guards (session + epoch + tab + request id; filter debounce seq; settings-save seq) so stale results are dropped. Leaving a workspace detaches pools synchronously via `PoolManager::take_profile` and closes them off the UI thread. Query cancellation uses a per-run `watch` flag checked in `grid-core` (`CoreError::Cancelled`).
- Profiles: JSON at `ProjectDirs::from("", "Grid", "Grid").config_dir()/profiles.json` (macOS `~/Library/Application Support/Grid.Grid/profiles.json`); `{version, legacy_import_completed, profiles:[{id,name,host,port,user,database}]}`; atomic 0600 writes on Unix; corrupt config surfaced, never overwritten. Passwords **never** in this file.
- Window settings: `settings.json` beside `profiles.json` (`state/settings.rs`: window width/height/maximized, sanitized on load, atomic save, debounced 600 ms after resize).
- Credentials: `keyring` 4.2 (`default-features = false, features = ["v1"]`), service `"Grid"`, account = profile id. Missing entry = `None`; failures surface as `CoreError::Keyring`, no plaintext fallback. Blank password on edit keeps the saved secret; `clear_saved_password` deletes it.
- Legacy import: inspect `~/.grid_connections.json` on startup only when config lacks `legacy_import_completed`; inspect never mutates, UI confirms first. `import_legacy` stores passwords in keyring, writes 0600 `.bak`, saves profiles, rewrites legacy file with blank passwords, rolls back on failure. Never log passwords.
- SQL escaping is behavior-locked by tests (identifiers double backticks; strings escape quotes/backslashes/control chars; full-row NULL-safe `<=>` matching for updates/deletes): preserve when editing builders in `grid-core::sql`.
- Table browser keeps 50 rows/page parity (no silent LIMITs anywhere, including the query editor's full results). `iced_table2` is GPL-3.0 — do not use it. Modals use the custom opaque stack overlay, not `iced_aw`.
- Packaging: keep `Cargo.lock` committed and versions pinned. Icons in `assets/icons/` (png source `app-icon.png`, generated `grid.icns`/`grid.ico`); regenerating: `sips` sizes + `iconutil` for icns (see git history/plan.md Phase 7 notes).
- Core API surface (all SQL in `grid-core`): `ConnectionProfile`, `PoolManager`, `test_connection`, `get_schema_overview`, `run_query*`, `server_version`, `run_table_page*`, `run_describe_table`/`run_show_indexes` (+ `_for_database` wrappers), `execute_action`, `CellValue`, `TableFilter`, `EditValue`/`parse_edit_value`, mutation/DDL wrappers and `sql::*` builders, `ProfileStore`/`KeyringStore`/`SecretStore`, legacy import APIs, `KEYRING_SERVICE`.
