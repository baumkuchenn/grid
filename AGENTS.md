# AGENTS.md

## Migration status (read first)
- **The shipping app is still Flutter.** Do not delete `lib/`, `rust/`, `rust_builder/`, or the Flutter platform folders until Phase 7 of [`plan.md`](plan.md) is complete.
- **Migration target:** Rust-native desktop app using **Iced** (fallback: egui per `plan.md` D2), in the `native/` Cargo workspace, for macOS, Windows, and Linux. Phase 0 technical gate passed (wgpu renderer); product-owner visual review is the remaining Phase 0 gate.
- **Tracker:** [`plan.md`](plan.md). Read its **Current status** and **Next action** before doing migration work; update the checkboxes, decision log, measurements, and progress log when you stop.
- **Scope rule:** while migrating, the Flutter app only gets critical fixes. New features go to the Iced app unless `plan.md` says otherwise.
- **Do not mix:** FRB regeneration belongs to the Flutter app. Native work must not edit `lib/src/rust/**` or `rust/src/frb_generated.rs`.
- **Native commands:** `cd native && cargo run -p grid-app`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`.
- **Native conventions:** `grid-core` must not depend on UI crates; keep MySQL SQL builders pure and unit-tested; use typed `CellValue`, not `Vec<Vec<String>>`; credentials go to the OS keyring, not JSON. UI never builds SQL inline.

## Legacy Flutter app (shipping until cutover)
- Grid is a desktop MySQL manager: Flutter UI + Rust `sqlx` core bridged with `flutter_rust_bridge` 2.12.0. README targets macOS/Windows/Linux; `android/`, `ios/`, `web/` are stock template shells (Dart code uses `dart:io`).
- Entry flow: `lib/main.dart` calls `RustLib.init()` and `loadSavedConnections()` before `runApp`; `ConnectionsPage` opens `WorkspacePage` for a `DatabaseConnection`.
- `lib/src/features/connections/`: `DatabaseConnection` (`url` -> `mysql://user[:pass]@host:port`, no percent-encoding), `ConnectionStorage` (plaintext JSON at `~/.grid_connections.json`, temp-dir fallback), global `connectionRepository` (`ChangeNotifier`, persists on add/remove/update).
- `lib/src/features/workspace/`:
  - `controllers/workspace_controller.dart`: `ValueNotifier` state (`schemaState`, `tabsState`, `connectionState`), 15s connection heartbeat timer (cancelled in `dispose`), CRUD orchestration.
  - `services/database_service.dart`: schema/DDL wrapper, but `TableDataView` and `QueryEditorView` call generated Rust bindings directly — not every DB call goes through the service.
  - `models/`: pure SQL builders/escaping (`table_page_sql.dart`, `filter_sql_export.dart`, `table_filter.dart`, `sql_identifier.dart`), unit-tested.
  - `widgets/`: UI; `lib/src/theme/muji_theme.dart` defines the Muji palette. Follow existing flat style (0.5px dividers, uppercase monospace labels, no elevation).
- Rust: bridge-exposed code is public items in `rust/src/api/simple.rs` (`rust/src/api/mod.rs` declares `pub mod simple`); `rust/src/lib.rs` = `pub mod api; mod frb_generated;`.
- FFI code is generated and checked in: `lib/src/rust/**` and `rust/src/frb_generated.rs`. Never hand-edit either. `flutter_rust_bridge.yaml` maps `crate::api` -> `lib/src/rust`.
- FRB versions are pinned in lockstep at 2.12.0 (Dart `flutter_rust_bridge: 2.12.0`, Rust `=2.12.0`). Install matching codegen (`cargo install flutter_rust_bridge_codegen --version 2.12.0`) and run `flutter_rust_bridge_codegen generate` from repo root after changing public Rust API items; don't bump one side alone.
- `rust_builder/` is FRB/cargokit build glue. Its vendored `cargokit/build_tool` Dart package has unresolved deps and is the sole source of root `flutter analyze` errors; don't edit it or chase those errors.

## SQL paths and Rust semantics
- Quote identifiers with `quoteMysqlIdentifier` (doubles embedded backticks); `TableFilter.toSql()` escapes `'` as `''`. Tests assert this escaping — preserve it when editing inline SQL.
- Table browser (`TableDataView`, 50 rows/page) uses `buildTablePageSql` + `runMysqlTablePage`: `dataQuery` gets filters + sort + LIMIT/OFFSET, `countQuery` gets filters only. Inserts/updates/deletes and `DESCRIBE`/`SHOW INDEX` in that widget still build inline SQL and call `runMysqlQuery` directly.
- Filter SQL export uses `buildFilteredSelectSql` (full SELECT, no LIMIT/OFFSET, optional ORDER BY, trailing `;`); filename comes from `buildSqlExportFileName`.
- Query editor executes arbitrary SQL via `runMysqlQuery` and returns all rows; full-result behavior is intentional until paging UX exists (`table_page_sql.dart` comment). Don't silently add limits.
- Rust pool cache is global and keyed by full URL; a non-empty `database` is appended to the URL for the pool lookup. Result cells are strings (`NULL`, `[BLOB]` for undecodable binary, placeholders/`ERROR` on decode failure). `execute_mysql_action` runs one unbound `sqlx::query` statement; `disable_fk` toggles `FOREIGN_KEY_CHECKS` on one acquired connection.

## Native app (Phase 0+)
- Layout (created in Phase 0): `native/Cargo.toml` (workspace), `native/crates/grid-core/` (sqlx + tokio, no UI deps; `CellValue`, `PoolManager`, `query::run_query`), `native/crates/grid-app/` (Iced UI: `theme.rs`, `app.rs`, `ui/table.rs`), `native/assets/fonts/` (Inter + JetBrains Mono with licenses), `native/vendor/iced-code-editor/` (0.8.0 patch).
- Renderer: default `wgpu` via `grid-app` feature `renderer-wgpu`; `cargo build --release -p grid-app --no-default-features --features renderer-tiny-skia` builds tiny-skia. iced-code-editor 0.8.0 forces Iced default features, so it is patched through `[patch.crates-io]` with `iced` `default-features = false`; keep that on the vendored copy.
- UI: Iced 0.14 with the declarative `view`/`Message`/`update` model; custom Muji theme; `iced_table` for the 50-row table page; `iced-code-editor` for SQL; `iced_aw` for modal/extras. `iced_table2` is GPL-3.0 — do not use it.
- Async: prefer Iced `Task::perform` with the `tokio` feature; if cancellation/streaming needs it, add a dedicated Tokio runtime + channel bridge behind a `Subscription`. Never block the UI thread.
- Core API: `ConnectionManager`, `SchemaService`, `TableService`, `QueryService`, `CellValue`, `TableFilter`, `PageRequest`. The UI must not build SQL inline; all SQL lives in `grid-core`.
- Credentials: `keyring` (macOS Keychain / Windows Credential Manager / Linux Secret Service). Treat `~/.grid_connections.json` as import-only; do not add new plaintext secrets.
- Packaging: `cargo-packager` in Phase 7. Pin versions and commit `native/Cargo.lock`.
- Spike-only knobs (Phase 0): `GRID_SPIKE_TAB=table|query` picks the startup tab; `GRID_SPIKE_HOST/PORT/USER/PASSWORD/DATABASE` override the local MySQL connection (defaults `127.0.0.1:3306`, root, empty password, `grid_spike`). Replace with saved profiles/keyring in Phase 2.

## Commands

### Legacy Flutter app (until cutover)
Use `fvm flutter` per README (no `.fvmrc` pins a version; plain `flutter` works too). Install deps: `fvm flutter pub get`.
- Tests (fast unit/widget tests; no DB or Rust native init required): `fvm flutter test`; focused: `fvm flutter test test/table_page_sql_test.dart`.
- Analyze (clean): `fvm flutter analyze lib test integration_test test_driver`. Plain `fvm flutter analyze` fails with pre-existing errors from `rust_builder/cargokit/build_tool`; always scope it.
- Rust compile check (`flutter test` never compiles Rust): `cd rust && cargo check`.
- Run app: `fvm flutter run -d macos` (or `-d windows` / `-d linux`); native build compiles Rust via cargokit.
- `integration_test/simple_test.dart` is the stale FRB template test expecting `"Result: Hello, Tom!"`; it doesn't match the current UI.

### Native app (`native/` workspace)
- Run: `cd native && cargo run -p grid-app`
- Test: `cd native && cargo test --workspace`
- Lint: `cd native && cargo clippy --workspace --all-targets -- -D warnings`
- Format: `cd native && cargo fmt --all -- --check`
- Release: `cd native && cargo build --release -p grid-app` (wgpu default)
- Tiny-skia release: `cd native && cargo build --release -p grid-app --no-default-features --features renderer-tiny-skia`
- Integration tests (MySQL): `cd native && GRID_TEST_MYSQL_URL='mysql://root:root@127.0.0.1:3306/grid_test' cargo test -p grid-core -- --ignored` (Phase 1 adds ignored tests)
- Local spike fixture (not committed): MySQL `grid_spike.orders` with 50 rows × 20 columns; create it in local MySQL before testing the query tab. Remember `native/target/` is gitignored and `native/Cargo.lock` must be committed.

## Repo conventions
- `plan.md` is the migration source of truth. Update it at the end of every session; do not rely on chat history.
- Keep docs minimal: `README.md` describes the shipping Flutter app with a migration notice; `AGENTS.md` holds agent instructions; `plan.md` is the tracker. Do not add `design.md` yet (plan.md D13); theme tokens live in `native/crates/grid-app/src/theme.rs`.
- No CI workflows, pre-commit, or custom lint/formatter config; `analysis_options.yaml` uses stock `flutter_lints`. Validation is manual: scoped analyze + tests (+ `cargo check`/codegen for Rust changes); native changes run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
- Keep new SQL-builder tests pure Dart under `test/` while the Flutter app is shipping; existing tests never call the Rust bridge. Port the same expectations to Rust tests in `grid-core` during Phase 1 — do not change escaping behavior silently.
- README covers setup and native shell tweaks: window maximize in `macos/Runner/MainFlutterWindow.swift` and `windows/runner/win32_window.cpp`, launcher icons via the `flutter_launcher_icons` block in `pubspec.yaml` (`assets/app_icon.png`). `test_parse.py` is an ad-hoc brace checker for `workspace_page.dart`, not a test.
- At Phase 7 cutover, rewrite this file for the native-only repo (remove legacy Flutter sections), update `README.md`, and remove Flutter/FRB files only after the parity gate passes.
