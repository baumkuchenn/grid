# Changelog

All notable changes to Grid are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and releases follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) via `vX.Y.Z` tags
on `main` (see `CONTRIBUTING.md`).

## [Unreleased]

### Added

- Inline SVG icon system (Stage 1 spike on `feat/icon-spike`, pending owner
  gate): vendored Apache-2.0 Material glyphs under `assets/icons/glyphs/`
  with a tintable `ui/icons.rs` helper, prototyped on the connection card
  and workspace header. See `docs/icon-spike.md`.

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
