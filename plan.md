# Grid — Roadmap & Decision Log

**Status:** Post-migration — v0.1.0 shipped 2026-12-25; the Flutter→Iced migration (Phases 0–7) is DONE and frozen in [`docs/migration-archive-2026-12-25.md`](docs/migration-archive-2026-12-25.md); Phase 8 (post-migration backlog, incl. UI parity + native menu) is next
**Last updated:** 2026-12-26
**Target:** Rust-native desktop app using **Iced** for macOS, Windows, and Linux
**Tracker:** this file. Update the status board and backlog when priorities change, and the decision log only when a decision changes; user-visible changes go to `CHANGELOG.md` `[Unreleased]`. The frozen migration archive (`docs/migration-archive-2026-12-25.md`) is not updated per session.
**Shipping app:** the native Iced app at the repo root (`crates/grid-app`, `crates/grid-core`). The Flutter app was removed at the Phase 7 cutover (2026-12-25) and is recoverable via branch `archive/flutter` and git tag `flutter-final`.

---

## How to use this file

This file is the handoff document between sessions. Start here, not from memory.

1. Read **Current status** and the **Phase 8 backlog** below.
2. Check the branch and working tree: `git status`, `git log --oneline -5`, `git branch --show-current`.
3. Work on one backlog item per PR (trunk-based branches via PR, `CONTRIBUTING.md` D24). Do not bundle feature work into parity/docs PRs.
4. Before merging, update:
   - the status board / **Next action** if priorities changed,
   - the **Decision log** (§2) only if a decision changed (new D-number; never rewrite D1–D24),
   - `CHANGELOG.md` `[Unreleased]` for user-visible changes,
   - `AGENTS.md` only if paths, commands, or conventions change.
   The frozen migration archive (`docs/migration-archive-2026-12-25.md`: old Phases 0–7, progress log, measurements) is historical record — do not update it per session.
5. If an item is blocked, write the blocker in the backlog table and what was tried.
6. Do not reintroduce Flutter/FRB files; the Flutter app is retired (`archive/flutter`, tag `flutter-final`).

**Status legend**

- `[ ]` todo
- `[~]` in progress
- `[x]` done
- `[!]` blocked
- `[-]` dropped or deferred (write why)

---

## Current status

| Item | Value |
|---|---|
| Current phase | Phase 8 — Post-migration backlog (this file restructured 2026-12-25; Phases 0–7 frozen in `docs/migration-archive-2026-12-25.md`) |
| Branch | `main` (trunk-based; `migration/iced` merged at cutover and deleted). Legacy Flutter preserved on `archive/flutter`. Branch/tag policy: `CONTRIBUTING.md` + `.github/rulesets/` (D24) |
| Native workspace | Repo root — `crates/grid-core` typed API/SQL builders/storage/keyring + unit & ignored MySQL/keyring integration tests; `crates/grid-app` full app (connections, workspace, table browser with editing/CRUD + DDL dialogs, query editor, in-window menu + About, persisted window settings); `vendor/iced-code-editor` patch; `.github/workflows/{ci,release}.yml` |
| Flutter app | Removed at cutover 2026-12-25; recoverable via branch `archive/flutter` (Flutter tree `09be98a` + the 2026-12-26 reference screenshots in `assets/archive-*.png`) + tag `flutter-final` (`9e15553`, the untouched pure pre-migration snapshot) + history |
| Last decision | D21–D23 (Phase 7): dark mode deferred (light Muji tokens are hardcoded across widget styles; no approval recorded — post-cutover work). Cutover executed: workspace moved from `native/` to the repo root, Flutter/FRB files removed, bundle id `com.baumkuchenn.grid`, minimum macOS 11.0, installers unsigned until signing secrets exist. In-window menu (File/Edit/View/Help + About) shipped per D9; `muda` native menu and Cmd/Ctrl+K palette deferred. Window size/maximized persist in `settings.json` (debounced save, sanitized load). Earlier: D20 query editor via `fetch_many` + `watch` cancellation; D19 full-row NULL-safe mutations; D18 request-id/debounce guards in the table browser. Post-migration (2026-12-25): D25 native menu bar via `muda` replaces the in-window menu; D26 UI parity with Flutter is an explicit goal; D27 uniform bundled Inter/JetBrains Mono on all OS (no per-OS system fonts, no bundled San Francisco — Apple license). D28 (2026-12-26): Dependabot #2–#5 merged; pinned toolchain raised 1.90.0 → 1.94.0 for sqlx 0.9.1 / rfd 0.18. D29 (2026-12-26): dark mode approved by the owner as Phase 8 work alongside the parity items (item 11), via token parameterization piggybacking items 3–5; supersedes D21's deferral. |
| Blockers | None. `v0.1.0` is published (GitHub Release with dmg/exe/msi/deb/AppImage + checksums — see progress log 2026-12-25 release row). Pending ops: code-signing secrets/notarization, Windows/Linux GUI QA. UI parity references are complete: Connections/Workspace supplied by the owner 2026-12-25; form/query/filter/inspector/DDL captured 2026-12-26 from `archive/flutter` into `assets/archive-*.png` (12 shots against a disposable demo database). |
| Open gate | None — Phase 7 closed 2026-12-25: local macOS evidence plus first remote CI run `51733297089` green on macOS/Windows/Linux (fmt/clippy/test/release-build). GitHub governance applied 2026-12-25 (D24): `archive/flutter` pushed before the `migration/iced` → `main` merge, rulesets for `main`/`archive/**`/`v*` tags active, governance templates added, first `v0.1.0` release verified end-to-end. Remaining ops only: Windows/Linux GUI QA, signing setup. |

**Next action:** Phase 8 backlog below — (0) sync the remaining `.md` files with this restructure (done), (1) icon spike, (2) native-menu (`muda`) spike, (3–5) UI parity PRs for Connections/Workspace/Table gated on owner screenshot comparison, with dark-mode token parameterization (item 11, D29) piggybacking the styles touched in 3–5 and the dark palette landing after it. Lower backlog: persistence, Dependabot triage (done), signing + Windows/Linux GUI QA, query-result cap.

---

## Phase 8 — Post-migration backlog

Confirmed with the product owner 2026-12-25. Reference screenshots supplied:
Flutter Connections + Workspace/Table vs current Iced (owner screenshots,
2026-12-25). Screenshots for the create/edit form, query editor, filter bar,
schema inspector, and DDL dialogs were captured 2026-12-26 by running
`archive/flutter` against a disposable demo database and stored as
`assets/archive-*.png` (12 files at 2940×1680, matching the owner references:
connection create/edit, query editor, filter bar, schema inspector, and all
seven DDL dialogs). Item 7's screenshot gate is satisfied.

Root cause of the UI gap vs Flutter (verified against `archive/flutter` code
and the current UI): tokens match, but Iced replaced Material icons with text
glyphs/badges (`DB`, `SQL`, `●`, `←`, `HIDE SIDEBAR`, …), redesigned headers
(left-aligned `GRID [MYSQL]` branding vs Flutter's centered AppBar titles),
and turned icon-only toolbar actions into always-visible text buttons. Font
family is Inter/JetBrains Mono bundled (D27) while Flutter used the OS default
sans with `monospace` only in spots; the visible difference is mostly that
mono is used ~everywhere in Iced today.

| # | Item | Gate / done criteria | Owner input? |
|---|---|---|---|
| 0 | Sync remaining `.md` files with this restructure (`AGENTS.md` plan-role lines, `README.md` plan link, `CONTRIBUTING.md` plan-update wording) — done in #8/#10 (`CONTRIBUTING.md` plan wording needed no change; its pin reference was updated with D28) | Docs-only PR; no wording conflicts with this file | No |
| 1 | Icon spike: inline SVG (Iced `svg` feature already enabled) vs icon font (`iced_fonts`); prototype on connection card + workspace header (~20 glyphs: search, add, close, back, sidebar, database, table, terminal, filter, download, info, copy, refresh, delete, ⋯, chevrons, expand) | Owner picks from screenshots; record choice (new decision if needed) | Yes — visual |
| 2 | Native menu bar via `muda` (D25): File/Edit/View/Help (+ app menu with About/Quit on macOS) in the OS menu bar beside the Apple logo/app name; events reuse existing `MenuItem` handlers; remove in-window strip where native works; de-duplicate accelerators vs Iced keyboard handling | macOS manual GUI check; Windows/Linux verified or `cfg` fallback to in-window menu | Yes — visual |
| 3 | Connections parity (D26/D27): centered `CONNECTIONS` title, plain-text `+ ADD CONNECTION`, 600px content column, search icon + clear `×` inside the field (overlay `stack` — Iced `text_input` has no adornments), database icon tile, sans detail line, hover `⋯` menu (Edit/Delete/Test — Test is an Iced addition kept discoverable) | Screenshot vs Flutter reference | Yes — visual |
| 4 | Workspace parity: centered `WORKSPACE — {NAME}`, icon back/sidebar toggles, `● Connected` (title case), sidebar search icon with `/` hint inside field, New Query icon, `DATABASES` + icon only, tree icons/selection/hover actions, tabs with icons + 3px top accent. **Open decision:** remove the Iced-only bottom status bar (recommendation: remove, to match Flutter) | Screenshot vs Flutter reference | Yes — visual + status-bar call |
| 5 | Table parity: icon-only toolbar + tooltips (`FILTER` stays labelled), conditional delete icon when rows selected, footer chevron icons without the REFRESH text button (refresh is a toolbar icon in Flutter), italic terracotta NULL, cell alignment checked vs Flutter `data_grid_view.dart`. Search fields in items 3–4 use the same overlay technique | Screenshot vs Flutter reference | Yes — visual |
| 6 | Font usage mapping (D27) lands inside items 3–5 per screen: mono only for titles/small labels/table headers/SQL editor; sans for cells/buttons/tree/status/footer; sizes to the Flutter scale (no 7.5–9.5px); add Inter Italic assets (+ license files) for italic NULL. Letter-spacing: accepted limitation (no API in Iced 0.14; no thin-space hacks) | No mono body cells/buttons; screenshot spot-check | Spot-check |
| 7 | Reference screenshots captured 2026-12-26 from `archive/flutter` (`assets/archive-*.png`): create/edit connection form, query editor, filter bar open, schema inspector modal, DDL dialogs | Gate satisfied — parity PRs for these screens may start against these references | Done |
| 8 | Persist tab layout + query history (one storage-format decision; extend `settings.json` / `state/workspace.rs`) | Restart restores tabs/history; tests | Decision needed |
| 9 | Dependabot triage — **done 2026-12-26**: #2 actions group, #3 tokio minor/patch, #5 rfd 0.18, #4 sqlx 0.9.1 all merged; sqlx 0.9 required the `AssertSqlSafe` adaptation on its branch (`fix(core)` commit), and the toolchain pin was raised 1.90.0 → 1.94.0 as its own decision D28 (#10) because sqlx 0.9.1 needs Rust 1.94 / rfd 0.18 needs 1.92 | Each PR merged or deferral recorded; any toolchain/MSRV bump is its own decision | Done (bump = D28) |
| 10 | Signing/notarization secrets + Windows/Linux GUI QA | Signed installers; QA matrix recorded | Yes — secrets/machines |
| 11 | Dark mode (approved by owner 2026-12-26, D29), after token parameterization (piggyback touched styles in items 3–5; no big-bang refactor) | Light theme unchanged; token-driven dark palette | Approved — scheduled with items 3–5 |
| 12 | Query-result cap/streaming for huge ad-hoc queries | Product decision first, then `grid-core` change | Decision needed |
| 13 | SSH tunneling / multi-DB support | Strategic; deferred until explicitly approved (D4) | Decision needed |

Verification per PR: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; UI PRs additionally owner screenshot comparison; core/query changes additionally the ignored MySQL integration test. `CHANGELOG.md` `[Unreleased]` for user-visible changes.

Non-goals for Phase 8: no bundled San Francisco (Apple license prohibits embedding/non-Apple use); no per-OS system-font split (D27 uniformity); macOS titlebar color follows OS appearance and is not a parity item; no guessing visuals for item 7 screens.

---

## Decision log (§2, living)

| ID | Decision | Rationale | Status |
|---|---|---|---|
| D1 | Use **Iced** as the primary UI framework | Declarative, retained `view`/`Message`/`update` model closest to Flutter; custom-rendered theme; MIT; cross-platform; `iced_table`, `iced-code-editor`, `iced_aw` cover the data-dense parts | Accepted |
| D2 | Fall back to **egui** if the Phase 0 gate fails | egui has the most mature table/editor crates and the lowest footprint; `grid-core` stays UI-agnostic so the fallback is cheap | Accepted as contingency |
| D3 | Keep the Flutter app until parity; build the new app in `native/` | Avoids a broken main branch and allows side-by-side comparison | Accepted |
| D4 | MySQL only for v1 | Matches current product; do not add a `DatabaseDriver` abstraction until a second DB is real | Accepted |
| D5 | Keep 50 rows/page for the table browser | Parity with current app; bounded memory; `iced_table` is not virtualized | Accepted |
| D6 | Use a typed `CellValue` enum, not `Vec<Vec<String>>` | Fewer allocations, correct alignment, copy/export, type-aware editing | Accepted |
| D7 | Store passwords in the OS keyring, not JSON | Closes the plaintext-credentials debt; use `keyring` (Keychain / Credential Manager / Secret Service) | Accepted |
| D8 | Choose the Iced renderer explicitly (`wgpu` vs `tiny-skia`) during Phase 0 | Measured release on macOS arm64: `wgpu` 15.04 MB binary / ~108.6 MB idle RSS / 240–372 ms cold start vs `tiny-skia` 12.03 MB / ~175.8 MB RSS / 324–415 ms cold start. `wgpu` is the default (`renderer-wgpu`); `tiny-skia` stays selectable behind `renderer-tiny-skia`. `iced-code-editor` 0.8.0 forces Iced defaults, so it is patched via local vendor (`native/vendor/iced-code-editor`) to disable Iced default features | Accepted |
| D9 | No native menu bar in v1; use an in-window menu | Iced has no first-class native menu bar; `muda` integration is extra work. Revisit after parity | Accepted |
| D10 | MIT/Apache-2.0 crates only | Keeps the project MIT. Do not use `iced_table2` (GPL-3.0); Slint is rejected for the same reason | Accepted |
| D11 | Keep the current SQL semantics and escaping | Existing Dart tests encode the behavior; port them to Rust | Accepted |
| D12 | New config path via `directories`; import old `~/.grid_connections.json` once | Old file contains plaintext passwords; migrate to keyring, then rewrite/back up | Accepted |
| D13 | Keep docs to `README.md`, `AGENTS.md`, `plan.md` until Phase 0; defer `design.md` | Avoid duplicated tokens and stale docs; theme tokens will live in `grid-app/src/theme.rs` as the source of truth. Revisit after Phase 0 if shared visual docs are needed | Accepted |
| D14 | Decode MySQL `DATETIME`/`TIMESTAMP` as wall-clock naive first; `execute_action` returns affected rows and always restores `FOREIGN_KEY_CHECKS` | Avoid a local-timezone shift on DATETIME values; never return a pooled connection with FK checks off; affected rows fits `QueryResult.affected_rows` | Accepted |
| D15 | Profiles live in `ProjectDirs::from("", "Grid", "Grid").config_dir()/profiles.json` (`version: 1`, `legacy_import_completed`, profiles without passwords) with atomic 0600 writes (temp sibling + rename); secrets live in OS keyring service `"Grid"`, account = profile id, using `keyring` 4.2 with `default-features = false, features = ["v1"]` (workspace `rust-version = "1.88"`). Legacy import is confirm-only, backs up to `.bak` (0600), moves passwords to keyring, and rewrites the old file with blank passwords; failures roll back secrets/config. | Closes the plaintext-credential debt without silent fallback; `keyring` 4.2's `v1` feature selects macOS Keychain / Windows Credential Manager / Linux Secret Service (zbus) and avoids unrelated store features; the legacy Flutter JSON stores `id,name,type,host,port,username,password` fields directly (the `url` getter was only in-memory), so the importer reads fields rather than re-parsing URLs | Accepted |
| D16 | `PoolManager::probe_connection` (throwaway single-connection pool + `grid-core::server_version`) replaces the Flutter `ConnectionManager` for form/card tests; `PoolManager::close_profile` drops all cached pools for a profile after edit/delete, and `GridApp` reads/writes keyring + config off the UI thread on `spawn_blocking`. | Testing an edited/unsaved profile must not poison or reuse cached pools; all SQL (including version lookup) stays in `grid-core`; UI never blocks on keyring/file I/O | Accepted |
| D17 | Workspace async results use workspace session id + connection epoch + schema/tab request ids; schema/heartbeat read only cached pools (`cached_pool`, `check_cached_connection`) without keyring access; leaving a workspace synchronously detaches pools via `PoolManager::take_profile` and closes them off the UI thread. | Late connect/schema/heartbeat results after leave/reconnect/refresh are dropped; reconnect never reads credentials to start a schema load or creates extra pools; immediate reopen cannot race an old close task and lose the new pool; all SQL stays in `grid-core`. | Accepted |
| D18 | Table browser state lives per tab in `TableTabState`; page/sort/filter results carry workspace session + connection epoch + tab + request ids and filter typing debounces 350 ms with a monotonic seq; inspector SQL (`DESCRIBE` + `SHOW INDEX`) lives in `grid-core` (`sql/inspector.rs` + profile/database pool wrappers) and lazily opens per-database pools after reading keyring off the UI thread; save dialog uses `rfd` 0.17.2 (0.18 needs Rust 1.92; workspace MSRV 1.88); table modals reuse the custom opaque `stack!` overlay rather than adding `iced_aw`. | Matches Flutter 50-row pages, filter operators, sort cycle, copy/inspector/export behavior while keeping all SQL in `grid-core`; request/debounce guards drop stale pages on filter/sort/page changes and connection loss; tab-scoped state survives tab switches; pinned `rfd` stays on MSRV 1.88 and custom modals keep the Muji flat style. | Accepted |
| D19 | Editing/CRUD keeps all SQL in `grid-core` (`sql/mutation.rs` + `mutation.rs`): add-row omits empty dialog fields so MySQL defaults apply (`INSERT INTO t () VALUES ()` when all empty); inline-cell updates match the full original row with NULL-safe `<=>` on every column and `LIMIT 1`; deletes match each selected full row with OR'd `<=>` conditions and `LIMIT n` (instead of Flutter's first-column key assumption); inline input is type-validated (`EditValue`/`parse_edit_value`/`is_editable_type`, BLOB/binary read-only) with explicit NULL toggle, Enter commit, Tab/Shift+Tab next/previous editable cell, Esc cancel; failures keep the editor/dialog open with the MySQL error, successes apply the cell locally and refetch; DDL dialogs (`create/rename/drop database`, `create/clone/truncate/drop table` with duplicate-data and FK-check options) carry request ids, keep errors open, close affected tabs + cached database pools, and refresh the schema. String literals escape quotes, backslashes and control chars (`escape_mysql_string`); identifiers use `quote_mysql_identifier`. | Matches current mutation/DDL behavior without assuming a primary key; prevents duplicate-row mass updates/deletes and SQL injection through identifiers/values; per-statement FK toggle uses `execute_action` on one connection and always restores checks; guarded request ids drop late results after reconnect/close. | Accepted |
| D20 | Query runs execute through `grid-core` `run_query`/`run_query_cancellable` (`fetch_many` on the MySQL text protocol): row-returning statements collect every row with typed cells and elapsed time; DML/DDL statements return `affected_rows` with no columns; multiple result sets append under the first set's columns. Cancellation is a per-run `tokio::sync::watch` flag owned by the tab state and checked between streamed rows in `grid-core` (`CoreError::Cancelled`); the UI invalidates the request id immediately so late results are dropped. History is in-memory per workspace session (most-recent-first, deduped, cap 50, click-to-load, clearable; persistence deferred). Query tabs run against the profile default database, matching the Flutter editor's empty database name. Cmd/Ctrl+Enter runs from the editor (the editor's inserted newline is undone, per the Phase 0 spike), Cmd/Ctrl+T/W open/close tabs, Cmd/Ctrl+R re-runs a non-empty query only when the editor is unfocused, and `/`, Cmd/Ctrl+F/B/R/C do not fire while the SQL editor has focus. Successful CREATE/DROP/ALTER/TRUNCATE/RENAME statements refresh the schema sidebar. | `fetch_many` is the only sqlx path that surfaces affected rows for arbitrary SQL without classifying statements by keyword (WITH/CALL/parenthesized selects keep working); full results preserve Flutter parity with no silent LIMIT and no new prompt; watch cancellation abandons streaming promptly and the discarded connection leaves the pool reusable (verified against local MySQL with `SELECT SLEEP(30)`); session-only history avoids a storage format decision before cutover. | Accepted |
| D21 | Dark mode deferred past cutover; ship the light Muji theme only. | The light palette is hardcoded as constants across ~40 widget style functions and 200+ text-color call sites (`theme.rs` styles ignore the passed `Theme`), so a credible dark theme means parameterizing every token through the theme — a post-cutover refactor, not a Phase 7 checkbox flip. No product-owner approval for dark mode was recorded (open question), and the task itself was conditional ("if approved"). Revisit after cutover with a token-parameterization pass. | Accepted |
| D22 | Cutover executed 2026-12-25: workspace moved `native/` → repo root (`Cargo.toml`, `crates/`, `vendor/`, `assets/`), Flutter/FRB files (`lib/`, `rust/`, `rust_builder/`, platform shells, `pubspec*`, FRB config) removed after tagging `flutter-final`. Bundle id `com.baumkuchenn.grid`, product name `Grid`, minimum macOS 11.0; `cargo-packager` metadata lives in `crates/grid-app/Cargo.toml`. Installers ship unsigned until signing secrets exist (documented in `release.yml`). | Parity phases 2–6 are complete on macOS with tests/integration/boot evidence; the Flutter app stays recoverable via the `flutter-final` tag and git history, so deletion is reversible. Root layout removes the asymmetric `native/` nesting (packager license/icon paths, CI working directory, fresh-clone commands) and satisfies the gate's "no Flutter/FRB references" once CI confirms Windows/Linux builds. | Accepted |
| D23 | Phase 7 polish ships: in-window menu bar (File/Edit/View/Help dropdowns + About dialog, wired to existing messages; Cmd/Ctrl+Q quits), persisted window size/maximized in `settings.json` beside `profiles.json` (atomic save, 600 ms debounce seq guard, load-time sanitize to ≥960×600), launch uses saved state with 1280×800/maximized defaults. `muda` native menus and the Cmd/Ctrl+K palette remain deferred. | D9 already chose the in-window menu for v1; the menu reuses existing handlers so it adds discoverability without new behavior. Window state is the small persisted-settings slice that fits this session: OS-level maximize toggles are not observable via Iced window events (only the menu toggle tracks `maximized`), and tab/session persistence needs a storage-format decision that should not be rushed at cutover. | Accepted |
| D24 | GitHub governance (2026-12-25): trunk-based branching — protected `main`, short-lived `feat/fix/chore/refactor/docs/test` branches via PR, `release/vX.Y` + `hotfix/*` only for patching old versions, frozen `archive/*`. Legacy Flutter preserved on `archive/flutter` from `09be98a` (pure pre-migration tree, pushed *before* the `migration/iced` → `main` merge overwrote `main`); `flutter-final` tag kept unmoved as a second snapshot. Rulesets (`.github/rulesets/`, applied idempotently by `scripts/github/apply-github-settings.sh`): `main` requires PR + 1 approval + CODEOWNERS review + green 3-OS CI + up-to-date branch, blocks force-push/delete/direct push, repository admins may bypass only via PR (`pull_request` mode, RepositoryRole 5) so a solo maintainer is not deadlocked by the approval rule; `archive/**` frozen the same way; `v*` tags cannot be deleted/updated. Releases are SemVer tags from `main` publishing a GitHub Release (installers + `SHA256SUMS.txt` + CHANGELOG section) instead of expiring workflow artifacts. CI/release actions are SHA-pinned (Dependabot updates them) and Rust is pinned to 1.90.0 via `rust-toolchain.toml` (oldest toolchain satisfying the committed lockfile — locked deps `ordered-float`/`uuid`/`aes` require ≥1.89–1.90 despite workspace MSRV 1.88). Governance files: `CODEOWNERS`, PR/issue templates, `SECURITY.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, Dependabot. | A long-lived `develop` branch (GitFlow) costs more merge overhead than this codebase's release cadence justifies; trunk-based with tag releases is enterprise-auditable without parallel-version machinery until a second supported version exists. Preserving legacy as an explicit branch (not only a tag) keeps it discoverable and checkout-able in the GitHub UI. `pull_request`-mode admin bypass keeps direct pushes blocked for everyone while letting the solo admin merge their own PRs; remove the bypass when a second maintainer joins. | Accepted |

| D25 | Native menu bar via `muda` replaces the in-window menu (owner decision 2026-12-25): File/Edit/View/Help (+ app menu with About/Quit on macOS) moves to the OS menu bar beside the Apple logo/app name; the always-visible in-window strip (`ui/menu.rs`) is removed where the native menu works. Events reuse the existing `MenuItem` handlers; native accelerators are de-duplicated against Iced keyboard handling. Windows/Linux: verified by spike, with `cfg` fallback to the in-window bar if native integration fails there. | macOS convention puts app menus in the system menu bar, not inside the window (owner screenshot comparison: in-window FILE/EDIT/VIEW/HELP strip vs Flutter's clean chrome). The in-window menu was only a v1 expedient (D9, shipped D23). | Accepted |
| D26 | UI parity with the Flutter app is now an explicit goal (owner decision 2026-12-25), reversing the migration non-goal "no pixel-identical port": match Flutter visuals on Connections, Workspace shell, and Table browser using owner screenshots + `archive/flutter` code as reference. Restore real icons (spike: inline SVG vs icon font), centered AppBar-style titles, icon-only actions with tooltips, hover `⋯` card menu, conditional delete icon, etc. Each screen lands as its own PR gated on owner screenshot comparison. macOS titlebar color is OS appearance, not app code, and is not a parity item. | Owner review of current Iced screens vs Flutter screenshots: pages still look very different chiefly because Iced substituted text glyphs/badges for icons and redesigned headers/toolbars, while tokens (colors/fonts) were preserved. | Accepted |
| D27 | Fonts stay uniform and bundled on all OS: Inter (SF-like, SIL OFL) for UI sans + JetBrains Mono, on macOS/Windows/Linux alike. Actual San Francisco is **not** bundled (Apple's SF license prohibits embedding it in other software and using it on non-Apple OSes); per-OS system fonts are rejected for uniformity. Font work is usage: mono only where Flutter used `monospace` (titles, small labels, table headers, SQL editor), sans elsewhere (cells, buttons, tree, status, footer); Flutter size scale (≥10px labels); add Inter Italic assets for italic NULL. Letter-spacing (Flutter titles) has no API in Iced 0.14 and is an accepted difference (no thin-space hacks). Supersedes the Phase 0 font rationale; the bundled choice itself is retained. | Owner wants one uniform look on all OS and likes the macOS-font appearance; Flutter itself bundled no UI font (OS defaults), but uniformity across OS is a deliberate product choice over per-OS defaults. | Accepted |

| D28 | Toolchain pin raised 1.90.0 → 1.94.0 (Dependabot triage, merged 2026-12-25/26: #2 actions group, #3 tokio 1.55, #5 rfd 0.18.0, #4 sqlx 0.9.1 incl. the `AssertSqlSafe` fix on its branch). sqlx 0.9.1 declares `rust-version = 1.94.0` and rfd 0.18.0 requires Rust 1.92, so neither builds on the old pin. The pin remains the oldest toolchain satisfying the committed `Cargo.lock`; workspace MSRV (`rust-version = "1.88"`) is unchanged — the pin is the build toolchain, not the MSRV promise. Pin references updated in `rust-toolchain.toml`, `AGENTS.md`, `README.md`, `CONTRIBUTING.md`, and `ci.yml`. | Deliberate bump per Phase 8 item 9 / the pin policy in `rust-toolchain.toml` ("bump deliberately, after a green build"): local and 3-OS CI builds were green on 1.94.0 at every step. | Accepted |
| D29 | Dark mode approved by the owner (2026-12-26) as Phase 8 work scheduled alongside the parity items (item 11): parameterize theme tokens through `theme.rs` first — piggybacking the styles touched in items 3–5, no big-bang refactor — then land a token-driven dark palette. Light theme remains the shipped default until the dark palette lands. | Supersedes D21's deferral: the owner has now approved dark mode and asked for it to be scheduled with the other Phase 8 work. The D21 rationale stands — tokens are currently hardcoded as constants across ~40 widget style functions and 200+ text-color call sites (`theme.rs` styles ignore the passed `Theme`), so parameterization must precede the palette. | Accepted |

**Superseded by D25–D29 / Phase 8:** D2 egui fallback (never invoked; Iced shipped), D3 `native/` layout (workspace at repo root since D22), D9/D23 in-window menu (→ D25), D13 docs scope (→ D24 governance docs), the Phase 0 Inter/JetBrains rationale (→ D27), and the "no pixel-identical port" non-goal (→ D26), and the 1.90.0 toolchain pin recorded in D24 (→ D28), and D21's dark-mode deferral (→ D29). All other D1–D24 decisions stand.

### Rejected options (short)

- **Flutter (stay):** cannot meet the bundle/RAM targets; engine cost is structural.
- **Tauri 2 + web UI:** easiest visual port, much smaller than Flutter, but WebView RAM is close to Flutter and it is not Rust-native UI.
- **Slint:** good declarative model, but GPLv3/royalty-free/commercial licensing and more custom grid work.
- **GPUI:** macOS-first and unstable API; fails the three-platform requirement.
- **Freya/Dioxus native:** 0.x maturity; too risky for a database client.
- **SwiftUI/AppKit:** excellent macOS result, but Windows/Linux become separate projects.

---

## Migration archive

The detailed Flutter→Iced migration record (original §1 and §§3–13: target
architecture, crate stack, Phases 0–7 with gate evidence, feature-parity
checklist, testing strategy, performance measurements, risks, open
questions, progress log, session handoff) was moved verbatim on 2026-12-25 to
[`docs/migration-archive-2026-12-25.md`](docs/migration-archive-2026-12-25.md).
It is frozen — do not update it per session — and where it conflicts with
this file's header, status board, Phase 8 backlog, or D25–D27, the newer text
wins (e.g. `native/` paths, `iced_aw` plans, egui fallback, and per-phase
"pending" notes there are historical). The decision log above (§2) stays in
this file and remains living.
