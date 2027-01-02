# Stage 2 native-menu spike — accelerator inventory & findings (plan.md Stage 2.1–2.4)

Date: 2026-12-27. Branch: `feat/native-menu-spike`. **Owner gate 2.3 passed
2027-01-02:** owner confirmed the macOS visual check and manual click
dispatch (screenshot below); synthetic clicks still cannot be driven
(TCC blocks assistive clicks, same gotcha as Stages 0–1).

## License & version check (D10 — MIT/Apache-2.0 only)

- `muda 0.19.3`: **Apache-2.0 OR MIT — PASS.** Single version in the tree
  (`cargo tree -i muda` → only `grid-app`).
- Pinned to `=0.19.3` because its `rust_version` is 1.73, so the workspace MSRV
  (1.88) still holds. muda ≥0.20 requires Rust 1.90 and ≥0.22 requires 1.92;
  those would silently raise the effective MSRV, so they were rejected for now
  (revisit if the MSRV itself is deliberately bumped, cf. D28).
- macOS-only target dependency (`[target.'cfg(target_os = "macos")'.dependencies]`,
  `default-features = false`): Windows/Linux builds are untouched and keep the
  in-window strip as the `cfg` fallback (D25) until verified natively (Stage 11).

## Accelerator inventory (2.1)

Current bindings live in `crates/grid-app/src/app.rs` (`app_event` /
`shortcut_message`) plus the text widgets/editor themselves:

| Shortcut | Today (Iced) | Fires when | Native menu (macOS) | Notes |
|---|---|---|---|---|
| Esc | `Message::Escape` (about/menu/dialog dismiss) | always, even if captured | — (Iced) | not a menu accelerator |
| Cmd/Ctrl+Enter | `RunQueryShortcut` | always (editor consumed it as newline; handler undoes it) | — (Iced) | no menu item; Run stays the editor button |
| Enter | `TableEditShortcut` | only if ignored | — (Iced) | inline cell edit |
| Tab / Shift+Tab | `TableTabShortcut` | only if ignored, no primary | — (Iced) | next/prev editable cell |
| `/` | `FocusSchemaSearch` | only if ignored | — (Iced) | workspace hint text |
| Cmd/Ctrl+F | `FocusSchemaSearch` | only if ignored; suppressed if SQL editor focused | **muda `SUPER+F`** | |
| Cmd/Ctrl+B | `ToggleSidebar` | only if ignored; suppressed if SQL editor focused | **muda `SUPER+B`** | |
| Cmd/Ctrl+R | `RefreshWorkspace` | only if ignored; suppressed if SQL editor focused | **muda `SUPER+R`** | query-tab re-run / schema refresh / reconnect |
| Cmd/Ctrl+C | `TableCopyShortcut` | only if ignored; query tab suppressed if editor focused | **none — stays Iced** | see below |
| Cmd/Ctrl+T | `OpenQueryTab` | only if ignored | **muda `SUPER+T`** | |
| Cmd/Ctrl+W | `CloseActiveTab` | only if ignored | **muda `SUPER+W`** (new File > Close Tab item) | |
| Cmd/Ctrl+Q | `Quit` | only if ignored | **muda `SUPER+Q`** | custom item, not predefined quit, so settings save still runs |
| Cmd/Ctrl+X/V/A/Z…, typing | text inputs / `iced-code-editor` internals | focused widget captures | — (no such menu items) | macOS menu key-equivalents are handled before `keyDown`, so no menu item may steal these |

**Why Copy gets no accelerator:** if the Edit menu owned Cmd+C, macOS would
consume it before the focused SQL editor/text field ever saw the key, and the
existing `TableCopyShortcut` handler intentionally no-ops while the editor is
focused — editor copy-selection would silently break. With no accelerator,
Cmd+C reaches the focused widget first and only falls through to table copy
when nothing consumed it, i.e. exactly today's behaviour. The in-window
fallback menu still shows the `⌘C` hint; the native Edit > Copy item is
hint-less by design.

**De-duplication (2.4):** `ui/native_menu.rs` owns the single spec table
(`ITEMS`: id/label/accelerator per `MenuItem`); on macOS `shortcut_message`
skips any primary letter the native menu owns (`owns_primary_shortcut`), so
each shortcut has exactly one binding. macOS additionally consumes menu key
equivalents before they reach the window, so there is no double-fire path.
Tests lock both halves (`app::tests::*`, `ui::native_menu::tests::*`) and run
per-platform (`#[cfg]` variants for the fallback platforms).

Accelerator-less native items: About (app menu + Help menu, two ids → one
handler), Back to Connections, Copy, Toggle Maximize.

## Prototype (2.2) & final wiring (2.4)

- `crates/grid-app/src/ui/native_menu.rs`: spec table + `item_for_id` mapping
  (unit-tested) + macOS menu construction (`Menu`/`Submenu`/`MenuItem::with_id`,
  `SUPER` = Cmd) + event polling.
- Installs from the first `WindowOpened` update (main thread, idempotent,
  root `Menu` leaked for the process lifetime). Installing in `main()` before
  `run()` was tried first and **failed**: winit overwrites the main menu when
  it creates the app, leaving only the app name — moving the install fixed it.
- Events: `Subscription::run(stream::channel)` polls
  `MenuEvent::receiver().try_recv()` every 50 ms and emits
  `Message::MenuItem(..)` — the exact message the in-window dropdowns send,
  so all handlers (incl. settings-saving Quit and Toggle Maximize) are reused.
- View: the in-window strip is omitted where `native_menu::ENABLED` (macOS)
  and kept unchanged on Windows/Linux. File dropdown gains Close Tab (⌘W) for
  fallback parity. About-dialog shortcut list is unchanged (no shortcut
  semantics changed), so no About edit was needed.

## Verification

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`:
  clean.
- `cargo test --workspace`: grid-app 71 passed (incl. 7 new), grid-core 38 passed, 4 ignored fixtures. Re-run 2027-01-02 at gate 2.3: fmt/clippy clean, same 71 + 38 passed.
- Windows/Linux cross-check from this macOS host is blocked by pre-existing
  cross-build issues (`openssl-sys`/missing native libs for sqlx); native CI
  runners remain authoritative (Stage 11). The first PR CI run caught a real
  bug here: the macOS-only `muda` target table sat in the middle of
  `[dependencies]`, silently making everything below it (`anyhow` …
  `serde_json`) macOS-only and breaking the Windows/Linux builds. Fixed
  2027-01-02 by moving the target table below all plain dependencies.
- Screenshot (outside the repo: opencode temp `grid-stage2-native-menu/shots/menubar-top.png`,
  isolated `HOME`, Keychains symlinked per Stage 0): OS menu bar shows
  `grid-app  File Edit View Help` beside the Apple logo, in-window strip gone.
  Synthetic menu clicks were blocked by TCC assistive-access (`-1719`), so
  click dispatch was verified by the owner's manual check at gate 2.3
  (passed 2027-01-02; re-captured as `shots/gate23-menubar.png`); the dispatch
  path is also unit-tested (`item_for_id`) and reuses the in-window handlers.
