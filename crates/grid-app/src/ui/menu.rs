//! In-window menu bar (Phase 7, D9: no native menu bar in v1) and the
//! About dialog. The bar is always visible at the top of the window; the
//! open dropdown is rendered by `app.rs` as a stack overlay below it.
//!
//! Since Stage 2 (D25) this is the `cfg` fallback: on macOS the native
//! menu (`ui/native_menu.rs`) replaces it and this strip is not shown.

use iced::widget::{button, column, container, opaque, row, text, Space};
use iced::{Alignment, Element, Fill};

use crate::app::{MenuItem, MenuKind, Message};
use crate::theme;

/// Height of the menu bar strip.
pub const BAR_HEIGHT: f32 = 32.0;
/// Width reserved per menu-bar button; dropdowns anchor at these offsets.
pub const ITEM_WIDTH: f32 = 68.0;

fn bar_button(kind: MenuKind, open: Option<MenuKind>) -> Element<'static, Message> {
    let active = open == Some(kind);
    button(
        text(kind.label())
            .font(theme::MONO_MEDIUM)
            .size(10.5)
            .color(if active {
                theme::SUMI_INK
            } else {
                theme::WOOD_ASH
            }),
    )
    .width(ITEM_WIDTH)
    .padding([6, 0])
    .style(move |theme, status| theme::tab_item_button(theme, status, active))
    .on_press(Message::MenuPressed(kind))
    .into()
}

pub fn menu_bar(open: Option<MenuKind>) -> Element<'static, Message> {
    let items = row(MenuKind::ALL.iter().map(|kind| bar_button(*kind, open))).spacing(2);

    container(row![items, Space::new().width(Fill)])
        .height(BAR_HEIGHT)
        .padding([0, 8])
        .style(theme::tab_strip_background)
        .into()
}

fn menu_entry(
    label: &'static str,
    hint: &'static str,
    item: MenuItem,
) -> Element<'static, Message> {
    button(
        row![
            text(label)
                .font(theme::SANS)
                .size(12.5)
                .color(theme::SUMI_INK)
                .width(Fill),
            text(hint)
                .font(theme::MONO)
                .size(10.5)
                .color(theme::WOOD_ASH),
        ]
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .style(theme::ghost_button)
    .on_press(Message::MenuItem(item))
    .into()
}

fn separator() -> Element<'static, Message> {
    container(Space::new().height(1.0))
        .style(theme::hairline_fill)
        .into()
}

pub fn menu_dropdown(kind: MenuKind) -> Element<'static, Message> {
    let entries: Vec<Element<'static, Message>> = match kind {
        MenuKind::File => vec![
            menu_entry("New Query Tab", "⌘T", MenuItem::NewQuery),
            menu_entry("Close Tab", "⌘W", MenuItem::CloseTab),
            menu_entry("Refresh", "⌘R", MenuItem::Refresh),
            separator(),
            menu_entry("Back to Connections", "", MenuItem::BackToConnections),
            menu_entry("Quit Grid", "⌘Q", MenuItem::Quit),
        ],
        MenuKind::Edit => vec![
            menu_entry("Copy", "⌘C", MenuItem::Copy),
            separator(),
            menu_entry("Focus Schema Search", "⌘F", MenuItem::FocusSchemaSearch),
        ],
        MenuKind::View => vec![
            menu_entry("Toggle Sidebar", "⌘B", MenuItem::ToggleSidebar),
            menu_entry("Toggle Maximize", "", MenuItem::ToggleMaximize),
        ],
        MenuKind::Help => vec![menu_entry("About Grid", "", MenuItem::About)],
    };

    let panel = column(entries).spacing(2).padding([6, 4]);

    container(panel)
        .width(240.0)
        .style(theme::modal_card)
        .into()
}

/// Left padding so the dropdown anchors under its menu-bar button.
pub fn dropdown_offset(kind: MenuKind) -> f32 {
    8.0 + kind.index() as f32 * (ITEM_WIDTH + 2.0)
}

pub fn about_dialog() -> Element<'static, Message> {
    let shortcuts = "\
⌘/Ctrl+T  New query tab      ⌘/Ctrl+W  Close tab\n\
⌘/Ctrl+R  Refresh / re-run   ⌘/Ctrl+Enter  Run query\n\
⌘/Ctrl+F  Focus filter       ⌘/Ctrl+B  Toggle sidebar\n\
Enter      Edit cell          Tab       Next cell while editing";

    let content = column![
        text("GRID")
            .font(theme::MONO_BOLD)
            .size(18.0)
            .color(theme::SUMI_INK),
        text(format!(
            "Native MySQL manager · v{}",
            env!("CARGO_PKG_VERSION")
        ))
        .font(theme::SANS)
        .size(12.5)
        .color(theme::WOOD_ASH),
        text(
            "Built with Rust, Iced, and sqlx. Passwords live in the OS \
              keyring, never in config files."
        )
        .font(theme::SANS)
        .size(12.5)
        .color(theme::SUMI_INK),
        text(shortcuts)
            .font(theme::MONO)
            .size(11.0)
            .color(theme::WOOD_ASH),
        text("MIT License")
            .font(theme::MONO_MEDIUM)
            .size(10.0)
            .color(theme::WOOD_ASH),
        row![Space::new().width(Fill), close_button()].align_y(Alignment::Center),
    ]
    .spacing(12);

    let card = container(content)
        .padding(24)
        .width(Fill)
        .max_width(440.0)
        .style(theme::modal_card);

    let backdrop = container(card)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .style(theme::modal_backdrop);

    opaque(backdrop)
}

fn close_button() -> Element<'static, Message> {
    button(
        text("CLOSE")
            .font(theme::MONO_MEDIUM)
            .size(10.0)
            .color(theme::WHITE),
    )
    .padding([7, 14])
    .style(theme::primary_button)
    .on_press(Message::AboutDismiss)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_bar_and_dropdowns_construct() {
        for kind in MenuKind::ALL {
            let _ = menu_bar(Some(kind));
            let _ = menu_dropdown(kind);
            assert!(dropdown_offset(kind) >= 8.0);
        }
        let _ = menu_bar(None);
    }

    #[test]
    fn dropdown_offsets_increase_left_to_right() {
        let offsets: Vec<f32> = MenuKind::ALL.iter().map(|k| dropdown_offset(*k)).collect();
        assert!(offsets.windows(2).all(|pair| pair[1] > pair[0]));
    }

    #[test]
    fn about_dialog_constructs() {
        let _ = about_dialog();
    }
}
