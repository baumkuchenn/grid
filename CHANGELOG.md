# Changelog

All notable changes to Grid are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and releases follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) via `vX.Y.Z` tags
on `main` (see `CONTRIBUTING.md`).

## [Unreleased]

### Added

- Inline SVG icon system (Stage 1, D30): vendored Apache-2.0 Material
  glyphs under `assets/icons/glyphs/` with a tintable `ui/icons.rs`
  helper, applied to the connection card and workspace header. See
  `docs/icon-spike.md`.
- Native macOS menu bar (Stage 2, D25): the OS menu bar (app menu +
  File/Edit/View/Help) now drives the existing menu handlers via `muda`,
  and the in-window menu strip is removed on macOS. Windows/Linux keep
  the in-window strip as fallback. Keyboard shortcuts are unchanged
  except that the native menu owns ⌘T/W/R/F/B/Q on macOS (⌘C stays with
  the focused editor/text field). See `docs/native-menu-spike.md`.
- Inter Italic bundled and registered (Stage 3), in the exact same v4.1
  build as the other bundled Inter faces, for upcoming table parity
  (italic NULL cells). Internal theme-token refactor (`Tokens::LIGHT`,
  named Muji Light theme); the light theme is pixel-unchanged.
- Connections screen parity with Flutter (Stage 4): centered
  `CONNECTIONS` title, plain-text `+ ADD CONNECTION` action, 600px
  content column, search/clear icons inside the search field, sans
  card detail line, and a hover `⋯` menu (Edit/Test/Delete) on each
  connection card. The screen's colors now resolve through theme
  tokens.

## [0.1.0] - 2026-12-25

First native release: the Rust/Iced desktop app replaces the retired Flutter app
(the Flutter code remains available on the `archive/flutter` branch and the
`flutter-final` tag).

### Added

- Connections screen with test-connection, profile persistence (JSON, no
  passwords), and passwords stored in the OS keyring.
- Workspace with schema sidebar, heartbeat/reconnect, and table/query tabs.
- Table browser: 50-row server-side pages, sorting, 12 filter operators with
  debounce, copy as TSV, schema inspector, and filter-SQL export.
- Editing and CRUD: inline cell editing, add/delete rows with NULL-safe
  full-row matching, database/table DDL dialogs.
- Query editor: Iced code editor, cancellable runs, elapsed/row-count status,
  session query history.
- One-time confirmed import of legacy plaintext `~/.grid_connections.json` into
  profiles + keyring, with backup and rollback.
- Persisted window size/maximized state, in-window menu bar, About dialog.
- Installers for macOS (`.app`/`.dmg`), Windows (NSIS), and Linux
  (`.deb`/AppImage) via `cargo-packager`, published on GitHub Releases with
  checksums. Builds are currently unsigned.
