# Stage 1 icon spike — inventory & findings (plan.md Stage 1.1–1.3)

Date: 2026-12-27. Branch: `feat/icon-spike`. **Owner gate 1.4 approved 2026-12-27: inline SVG (D30).**

## Sources

- Current Iced glyphs: `crates/grid-app/src/ui/*.rs` (text glyphs/badges).
- Flutter counterparts: `archive/flutter` (`lib/src/features/connections|workspace/**`), verified by reading the Dart sources on that branch.
- Glyph assets: Material Design Icons (`google/material-design-icons`, commit `10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7`), 24px SVGs vendored into `assets/icons/glyphs/` (31 glyphs, ~136 KB total). Filled style = Flutter `Icons.<name>`; outlined style = Flutter `Icons.<name>_outlined` / `<name>_outline`.
- **License check (D10 — MIT/Apache-2.0 only): PASS.** Material Design Icons is Apache-2.0; the full text is vendored as `assets/icons/glyphs/LICENSE-material-design-icons.txt`. The `iced_fonts` alternative (1.3) was not needed (see Findings) and its crate metadata shows no machine-readable license, so it would need a fresh check before any use.

## Inventory (current text glyph → Flutter icon → vendored file)

| Glyph today | Current Iced location(s) | Flutter counterpart | Vendored (`assets/icons/glyphs/`) |
|---|---|---|---|
| `DB` badge | `connections.rs` connection-card tile | `Icons.dns_outlined` 18px Wood Ash (`connections_page.dart`) | `dns_outlined.svg` |
| `←` + label | `workspace.rs` header back; `connections.rs` form back | `Icons.arrow_back` 20px, icon-only (`workspace_page.dart`) | `arrow_back.svg` |
| `HIDE/SHOW SIDEBAR` text | `workspace.rs` header toggle | `Icons.menu_open` / `Icons.menu` 20px, tooltip "Toggle Sidebar" (`workspace_page.dart`) | `menu_open.svg`, `menu.svg` |
| (none — placeholder only) | `connections.rs` search field | `Icons.search` 16px prefix (`connections_page.dart`) | `search.svg` |
| (none) | `workspace.rs` sidebar search | `Icons.search` 16px prefix (`workspace_sidebar.dart`) | `search.svg` |
| `×` clear search | `workspace.rs` sidebar search trailing | `Icons.clear` 14px (`workspace_sidebar.dart`, `connections_page.dart`) | `clear.svg` |
| `+` | `+ ADD CONNECTION` (`connections.rs`), `+ NEW` db (`workspace.rs`), `+ ADD ROW`, `+ ADD FILTER` (`table.rs`) | `Icons.add` (`connections_page.dart`, `workspace_sidebar.dart`, `table_data_view.dart`) | `add.svg` |
| `×` close | tab close (`workspace.rs`), filter-rule remove + inspector close (`table.rs`) | `Icons.close` 14px (`workspace_tabs_bar.dart`, `table_data_view.dart`) | `close.svg` |
| `SQL` badge | `workspace.rs` New Query row; tab badge (`state/workspace.rs` `badge()`) | `Icons.terminal_outlined` 16px / tab 14px (`workspace_sidebar.dart`, `workspace_tabs_bar.dart`) | `terminal_outlined.svg` |
| `TBL` text/badge | `workspace.rs` sidebar table rows; tab badge | `Icons.table_chart_outlined` 16px / tab 14px (`workspace_sidebar.dart`, `workspace_tabs_bar.dart`) | `table_chart_outlined.svg` |
| (badge only, no db icon) | `workspace.rs` sidebar database rows | `Icons.dns_outlined` 16px (`workspace_sidebar.dart`) | `dns_outlined.svg` |
| `>` / `v` text | `workspace.rs` schema-tree expand toggle | Material `ExpansionTile` default expand icon (`workspace_sidebar.dart`) | `expand_more.svg` |
| `●` text dot | status dots everywhere (`workspace.rs` header/status bar, `connections.rs` test status, `table.rs` banners, `query.rs`) | Custom breathing dot widget, not an icon (`workspace_page.dart` `_BreathingConnectionDot`); success/error banners use icons below | `circle.svg` for the spike; parity stages may keep a drawn container dot |
| `←` / `→` text | `table.rs` footer paging | `Icons.chevron_left` / `chevron_right` 20px (`table_data_view.dart`) | `chevron_left.svg`, `chevron_right.svg` |
| `↑` / `↓` text | `table.rs` column sort headers | `Icons.arrow_upward` / `arrow_downward` 11px (`data_grid_view.dart`) | `arrow_upward.svg`, `arrow_downward.svg` |
| `✓` / `–` text | `table.rs` selection checkboxes; `workspace.rs` DDL checkbox | Material `Checkbox` widget (no explicit icon) (`data_grid_view.dart`) | `check.svg` |
| (text buttons only) | `table.rs` toolbar: FILTER/EXPORT SQL/SCHEMA/COPY ALL/COPY/DELETE/+ ADD ROW | `filter_alt_outlined`+label, `file_download_outlined`, `info_outline`, `copy_all`, `delete_outline` (conditional), `add`, `refresh` — all icon-only w/ tooltips (`table_data_view.dart`) | `filter_alt_outlined.svg`, `file_download_outlined.svg`, `info_outlined.svg`, `copy_all.svg`, `delete_outlined.svg`, `add.svg`, `refresh.svg` |
| `REFRESH` text | `table.rs` footer; `workspace.rs` sidebar schema refresh | `Icons.refresh` 16px toolbar (`table_data_view.dart`) | `refresh.svg` |
| `×` remove filter | `table.rs` filter bar | `Icons.close` 14px, tooltip "Remove rule" (`table_data_view.dart`) | `close.svg` |
| (text TEST/EDIT/DELETE) | `connections.rs` card actions | `Icons.more_horiz` hover popup (`connections_page.dart`) | `more_horiz.svg` |
| (text TBL+/REN/DROP/COPY/TRUNC) | `workspace.rs` sidebar row actions | `Icons.more_vert` (db, `workspace_sidebar.dart`), `Icons.more_horiz` (table) hover popups | `more_vert.svg`, `more_horiz.svg` |
| (none) | `query.rs` run button / status | `Icons.play_arrow` 14px (`query_editor_view.dart`), `Icons.edit_note` 16px db label | `play_arrow.svg`, `edit_note.svg` |
| `●` success/error | `query.rs`/`table.rs` banners | `Icons.check_circle_outline` 14px, `Icons.error_outline` 32px (`query_editor_view.dart`, `table_data_view.dart`) | `check_circle_outlined.svg`, `error_outlined.svg` |
| `✓` copied snackbar | — (Iced: clipboard, no snackbar) | `Icons.check_circle` 16px (`washi_ledger_dialog.dart`) | `check_circle.svg` |
| `×` close | `query.rs` history/status (text buttons) | `Icons.info_outline` inspector header, `Icons.copy` dialog buttons (`table_data_view.dart`, `washi_ledger_dialog.dart`) | `info_outlined.svg`, `content_copy.svg` |

Out of scope for the spike (parity stages): the `●` breathing-dot animation and hover popups are widget behavior, not glyph swaps.

## Prototype (1.2, spike branch only)

- `crates/grid-app/src/ui/icons.rs`: `icon(Icon, size, color) -> Element<'static, Message>` — inlines the vendored SVG bytes (`Handle::from_memory`) and tints via the Iced 0.14 `svg` widget `Style { color }` (the whole glyph is painted with the filter color, ignoring intrinsic colors).
- Applied **only** where Stage 1.2 allows:
  - Connection card tile (`connections.rs`): `DB` text → `DnsOutlined` 18px Wood Ash (Flutter's exact size/tint).
  - Workspace header (`workspace.rs`): back button `← CONNECTIONS` → `ArrowBack` 16px + kept label; sidebar toggle → `MenuOpen`/`Menu` 16px + kept label; status `●` → `Circle` 8px with the existing dynamic state color. (Labels kept: layout parity is Stages 4–5, not this spike.)
- No new dependency: the root `Cargo.toml` already enables Iced's `svg` feature. Glyph bytes are `include_bytes!`-inlined (no runtime file paths).

## Findings (1.3 gate: icon font only if SVG tinting/sharpness hurts)

- **Tinting works.** Iced 0.14's svg widget paints the entire glyph with `Style.color`; static tints (Wood Ash) render correctly, and the color is a plain constructor argument, so the dynamic status color and a future dark palette (Stage 8) need no asset changes.
- **Sharpness:** the connection-card screenshot is crisp at 18px; the workspace-header screenshot shows the 16px back/sidebar icons crisp and the 8px status circle cleanly tinted with its dynamic state color.
- **Conclusion:** the `iced_fonts` variant (1.3) is not triggered. Revisit only if the workspace-header screenshot shows rasterization problems at small sizes.

## Screenshots (outside the repo: opencode temp `grid-stage1-icon-spike/shots/`)

- `connections-spike.png` — card with `dns_outlined` tile. Captured 2026-12-27 (isolated `HOME` from Stage 0, seeded profile, `screencapture -l`).
- `workspace-spike.png` — header with `arrow_back` / `menu_open` icons + dynamic-tinted 8px status circle, CONNECTED against local MySQL. Captured 2026-12-27 after one manual card click (synthetic clicks are blocked by macOS TCC, same gotcha as Stage 0).

## Verification

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (grid-app 64 passed incl. new icon-construction test, grid-core 38 passed, 4 ignored fixtures).
