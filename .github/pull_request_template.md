## Summary

<!-- What changed and why. Link the issue: Closes #123 -->

## Type

- [ ] feat / fix / refactor / chore / docs / test (Conventional Commits title, e.g. `feat(core): ...`)

## Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] GUI changes verified by hand (macOS, and note Windows/Linux status)
- [ ] No credentials, passwords, or secrets added (passwords only via OS keyring, never JSON/logs)
- [ ] SQL lives in `grid-core` only; the UI builds no SQL inline
- [ ] `plan.md` / `AGENTS.md` updated if behavior, paths, or decisions changed
- [ ] `CHANGELOG.md` `[Unreleased]` updated if user-visible

## Screenshots / evidence

<!-- Before/after for UI changes; CI link otherwise. -->
