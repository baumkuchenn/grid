# Grid

Grid is a minimalist, high-performance native desktop MySQL manager written in Rust with [Iced](https://iced.rs). It is heavily inspired by the Muji design philosophy: washi cream, sumi ink, muji red, hairline dividers, flat surfaces, no shadows — a calm, focused workspace without visual clutter.

The UI (`grid-app`) is a thin Iced layer over a UI-agnostic Rust core (`grid-core`) built on `sqlx`/Tokio. All SQL — builders, escaping, mutations, DDL — lives in `grid-core` and is unit-tested there. Passwords are stored in the OS keyring (macOS Keychain, Windows Credential Manager, Linux Secret Service), never in config files.

<p align="center">
  <img src="assets/connections.png" width="48%" alt="Grid Connections Page" />
  <img src="assets/workspaces.png" width="48%" alt="Grid Workspace Page" />
</p>

## Features

- **Connections**: list/search, create/edit/delete with connection testing, optional default database. Profiles are JSON in the platform config dir; passwords live in the OS keyring.
- **Legacy import**: one-time, confirmation-gated import from the old plaintext `~/.grid_connections.json` (backs up the old file, moves passwords to the keyring, rewrites it without passwords).
- **Workspace**: schema sidebar with search, expandable database/table tree, TBL/SQL tabs, 15-second connection heartbeat with offline banner and reconnect.
- **Table browser**: 50-row server-side pages, sort (asc/desc/clear), 12 filter operators with debounce, copy cell/row/results as TSV, `DESCRIBE`/`SHOW INDEX` inspector, filter-SQL export preview + save dialog.
- **Editing & CRUD**: inline cell editing (type-validated, NULL toggle, Enter commit, Tab/Shift+Tab navigation, Esc cancel), add row (empty fields omitted so MySQL defaults apply), delete selected rows with full-row NULL-safe matching, database/table DDL dialogs (create/rename/drop database; create/clone/truncate/drop table) with destructive confirmations.
- **Query editor**: SQL syntax highlighting with line numbers, run (button or Cmd/Ctrl+Enter) and cancel, elapsed time + rows-returned/affected status, read-only result grid, readable MySQL error panel, in-memory per-session history.
- **Keyboard-first**: `/` and Cmd/Ctrl+F focus search/filter, Cmd/Ctrl+B sidebar, Cmd/Ctrl+R refresh/re-run, Cmd/Ctrl+T/W tabs, Cmd/Ctrl+C copy, Cmd/Ctrl+Q quit — plus an in-window File/Edit/View/Help menu and an About dialog.

## Architecture

```text
crates/
├─ grid-core/   # UI-agnostic MySQL core: typed CellValue, PoolManager,
│               # pure SQL builders (identifier/filters/page/export/
│               # inspector/mutation), profile storage, keyring secrets
└─ grid-app/    # Iced UI: connections + workspace screens, Muji theme
                # (theme.rs), state/, ui/
vendor/
└─ iced-code-editor/  # patched 0.8.0 (disables iced default features, D8)
assets/
├─ fonts/       # Inter + JetBrains Mono (with licenses)
└─ icons/       # app icon sources for packaging (png/icns/ico)
```

Rules that keep the core reusable: `grid-core` has no UI dependencies; the UI never builds SQL inline; every async result is guarded by session/epoch/tab/request ids so stale pages never overwrite fresh ones; blocking keyring/file I/O runs on `spawn_blocking`.

## Prerequisites

- Rust **1.94.0**, pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (rustup installs it automatically; the pin tracks the oldest toolchain satisfying the committed `Cargo.lock` — sqlx 0.9.1 requires Rust 1.94 — whose dependencies require more than the workspace MSRV `rust-version = "1.88"`), via [rustup](https://rustup.rs)
- A MySQL 8+ server to connect to (local development servers on `127.0.0.1` recommended)

Linux build dependencies (Iced x11/wayland + sqlx native-tls):

```bash
sudo apt-get install -y pkg-config libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libudev-dev
```

## Development

```bash
cargo run -p grid-app          # run the app (debug)
cargo test --workspace         # unit tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build --release -p grid-app   # release binary (wgpu renderer, default)
cargo build --release -p grid-app --no-default-features --features renderer-tiny-skia
```

Integration tests are opt-in and use disposable fixtures only:

```bash
GRID_TEST_MYSQL_URL='mysql://root@127.0.0.1:3306/grid_test' \
  cargo test -p grid-core --test mysql_integration -- --ignored
cargo test -p grid-core --test keyring_integration -- --ignored   # uses the real OS keyring, cleans up after itself
```

Manual smoke tests without touching real profiles: run with an isolated `HOME` pointing at a temp directory (config lands in `$HOME/Library/Application Support/Grid.Grid/` on macOS).

## Configuration & security

- Profiles: `profiles.json` in the platform config dir (`ProjectDirs::from("", "Grid", "Grid")`) — id/name/host/port/user/database only, **never passwords**. Atomic writes; a corrupt file is surfaced, never overwritten.
- Passwords: OS keyring service `Grid`, account = profile id. No plaintext fallback if the keyring is unavailable.
- Window settings: `settings.json` next to `profiles.json` (window size/maximized restored on launch).
- Roadmap and design decisions: [`plan.md`](plan.md). Full Flutter→Iced migration history (Phases 0–7): [`docs/migration-archive-2026-12-25.md`](docs/migration-archive-2026-12-25.md). Agent/contributor conventions: [`AGENTS.md`](AGENTS.md).

## Packaging & releases

Installers are produced with [`cargo-packager`](https://github.com/burtawicz/cargo-packager) using the metadata in `crates/grid-app/Cargo.toml` (`[package.metadata.packager]`, bundle id `com.baumkuchenn.grid`):

```bash
cargo install cargo-packager --locked
cargo build --release -p grid-app
cargo packager --release --packages grid-app --formats app,dmg      # macOS (.dmg)
cargo packager --release --packages grid-app --formats nsis         # Windows (.exe; needs NSIS)
cargo packager --release --packages grid-app --formats deb,appimage # Linux
```

CI (`.github/workflows/ci.yml`) runs fmt/clippy/test/release-build on macOS, Windows, and Linux for every push/PR. Tagging `vX.Y.Z` triggers `.github/workflows/release.yml`, which packages installers on all three OSes and publishes a GitHub Release with the installers, `SHA256SUMS.txt`, and the matching [`CHANGELOG.md`](CHANGELOG.md) section as release notes.

**Signing status:** release artifacts are currently **unsigned** (no code-signing/notarization secrets are configured) — verify them against the release's `SHA256SUMS.txt`. The release workflow documents the secrets to add when signing is set up; see the header comment in `.github/workflows/release.yml`.

## Branching & legacy Flutter

Development is trunk-based on protected `main` with short-lived `feat/*` / `fix/*` / `chore/*` branches merged via PR; releases are SemVer tags from `main`. The full model (branch rules, Conventional Commits, release process, and the ruleset definitions in `.github/rulesets/`) is in [`CONTRIBUTING.md`](CONTRIBUTING.md).

The retired Flutter app is preserved, unsupported, on the **`archive/flutter`** branch (the pre-migration Flutter tree plus the 2026-12-26 reference screenshots in `assets/archive-*.png`), with the `flutter-final` tag keeping the pure pre-migration snapshot untouched.

## Performance (macOS arm64, release, wgpu)

| Metric | Target | Measured |
|---|---|---|
| Binary | < 25 MB | 15.61 MB |
| macOS DMG | — | ~11 MB |
| Idle RAM (10 s) | < 120 MB | ~100 MB RSS |
| Cold start | < 400 ms | ~200–250 ms warm (first launch after build slower) |

## License

Distributed under the MIT License. See [`LICENSE`](LICENSE). Bundled fonts: Inter (SIL OFL) and JetBrains Mono (OFL) — see `assets/fonts/*-LICENSE.txt` / `*-OFL.txt`.
