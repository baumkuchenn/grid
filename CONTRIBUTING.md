# Contributing to Grid

## Branching model (trunk-based)

`main` is the trunk and is always releasable. It is protected by a ruleset
(`.github/rulesets/main.json`, applied with `scripts/github/apply-github-settings.sh`):
direct pushes are rejected, every change arrives via a pull request with one
approval and green CI on macOS/Windows/Linux.

| Branch | Purpose | Lifetime |
|---|---|---|
| `main` | Trunk, always releasable | permanent |
| `feat/<slug>`, `fix/<slug>`, `chore/<slug>`, `refactor/<slug>`, `docs/<slug>`, `test/<slug>` | Short-lived work branches off `main` | deleted after merge |
| `release/vX.Y` | Only when an old version needs stabilization/patching | until superseded |
| `hotfix/<slug>` | Urgent fix, branched from the release tag, PR to `main` **and** the release branch | deleted after merge |
| `archive/*` | Frozen history (e.g. `archive/flutter`, the retired Flutter app) | permanent, protected, no feature work |

Rules:

- Branch from up-to-date `main`; keep branches short (days, not weeks).
- Head branches are auto-deleted after merge (repository setting).
- Force-push and deletion are blocked on `main`, `archive/**`, and `v*` tags.
- Archive branches require a pull request for maintenance changes. They do not
  require an approving review while the repository has a single maintainer.
- Repository admins may bypass the `main` ruleset **only through a pull
  request** (`pull_request` bypass mode) — direct pushes stay blocked for everyone.

Legacy Flutter code lives on `archive/flutter` (the pre-migration Flutter tree,
plus the 2026-12-26 UI-parity reference screenshots under
`assets/archive-*.png`); tag `flutter-final` remains the untouched pure-tree
snapshot. Neither is supported; see `SECURITY.md`.

## Commits and pull requests

- Commit titles follow [Conventional Commits](https://www.conventionalcommits.org):
  `feat(core): …`, `fix(app): …`, `chore(ci): …`. The squash-merge title becomes
  the permanent history entry, so make PR titles conventional too.
- Fill in the PR template honestly: fmt/clippy/test results, manual GUI checks,
  screenshots for UI changes.
- Architecture rules (full list in `AGENTS.md`): all SQL lives in `grid-core`;
  `grid-core` has no UI dependencies; credentials only in the OS keyring.
- Update `CHANGELOG.md` `[Unreleased]` for user-visible changes, and `plan.md`
  when a decision changes.

## Local checks (toolchain is pinned)

`rust-toolchain.toml` pins Rust **1.94.0** (the oldest toolchain that builds the committed `Cargo.lock` — sqlx 0.9.1 requires Rust 1.94, and several locked dependencies sit above the workspace `rust-version = "1.88"`; bump the pin deliberately after a green build) with `rustfmt`
and `clippy`; rustup installs it automatically on the first `cargo` command.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p grid-app
```

## Releases

Releases are SemVer tags `vX.Y.Z` cut from `main` (annotated tags preferred).
Tagging triggers `.github/workflows/release.yml`, which builds installers for
macOS/Windows/Linux and publishes a GitHub Release with `SHA256SUMS.txt`.
Bump the workspace version in the root `Cargo.toml` and move the
`CHANGELOG.md` `[Unreleased]` section under the new version in the same commit
that gets tagged. `v*` tags are protected by `.github/rulesets/release-tags.json`.
