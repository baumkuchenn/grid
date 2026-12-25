// Widget styles for the workspace, table, and editor land with their screens
// in Phases 3–6; keep the design system complete in one module.
#![allow(dead_code)]

//! Muji design tokens and widget styles.
//!
//! The palette mirrors `lib/src/theme/muji_theme.dart` so the native app keeps
//! the same visual language: washi cream, sumi ink, muji red, 0.5px dividers,
//! flat surfaces, no elevation.

use iced::border;
use iced::theme::palette::{self, Pair};
use iced::widget::overlay::menu;
use iced::widget::{button, container, pick_list, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme};
use iced_code_editor::{theme as editor_theme, TokenColors};

pub const WASHI_CREAM: Color = Color::from_rgb8(0xFA, 0xF8, 0xF5);
pub const KRAFT_SAND: Color = Color::from_rgb8(0xF3, 0xEF, 0xE9);
pub const SUMI_INK: Color = Color::from_rgb8(0x2D, 0x2D, 0x2D);
pub const WOOD_ASH: Color = Color::from_rgb8(0x73, 0x72, 0x6F);
pub const MUJI_RED: Color = Color::from_rgb8(0x7F, 0x00, 0x19);
pub const MOSS_GREEN: Color = Color::from_rgb8(0x5A, 0x6B, 0x5C);
pub const TERRACOTTA: Color = Color::from_rgb8(0xAC, 0x6B, 0x62);
pub const DIVIDER_CLAY: Color = Color::from_rgb8(0xE8, 0xE5, 0xDF);
pub const WHITE: Color = Color::from_rgb8(0xFF, 0xFF, 0xFF);
pub const HINT: Color = Color::from_rgb8(0xC4, 0xC2, 0xBC);

pub const RADIUS: f32 = 4.0;
pub const HAIRLINE: f32 = 0.5;

pub const SANS: Font = Font::with_name("Inter");
pub const SANS_MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..SANS
};
pub const SANS_SEMIBOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..SANS
};
pub const MONO: Font = Font::with_name("JetBrains Mono");
pub const MONO_MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..MONO
};
pub const MONO_BOLD: Font = Font {
    weight: iced::font::Weight::Bold,
    ..MONO
};

fn pair(color: Color, text: Color) -> Pair {
    Pair { color, text }
}

/// Build the custom Muji Iced theme, including an explicit extended palette so
/// `extended_palette()` (used by `iced_table` and iced-code-editor) resolves to
/// the same tokens.
pub fn muji() -> Theme {
    let base_palette = iced::theme::Palette {
        background: WASHI_CREAM,
        text: SUMI_INK,
        primary: MUJI_RED,
        success: MOSS_GREEN,
        warning: TERRACOTTA,
        danger: TERRACOTTA,
    };

    Theme::custom_with_fn("Muji", base_palette, |p| {
        let mut extended = palette::Extended::generate(p);

        extended.background.base = pair(WHITE, SUMI_INK);
        extended.background.weakest = pair(WASHI_CREAM, SUMI_INK);
        extended.background.weaker = pair(WASHI_CREAM, SUMI_INK);
        extended.background.weak = pair(WASHI_CREAM, SUMI_INK);
        extended.background.neutral = pair(KRAFT_SAND, SUMI_INK);
        extended.background.strong = pair(KRAFT_SAND, SUMI_INK);
        extended.background.stronger = pair(DIVIDER_CLAY, SUMI_INK);
        extended.background.strongest = pair(DIVIDER_CLAY, SUMI_INK);

        extended
    })
}

/// Editor style matching Muji (light card, kraft gutter, muted syntax).
pub fn editor_style(theme: &Theme) -> editor_theme::Style {
    let mut style = editor_theme::from_iced_theme(theme);
    style.background = WHITE;
    style.text_color = SUMI_INK;
    style.gutter_background = KRAFT_SAND;
    style.gutter_border = DIVIDER_CLAY;
    style.line_number_color = WOOD_ASH;
    style.scrollbar_background = WHITE;
    style.scroller_color = DIVIDER_CLAY;
    style.current_line_highlight = Color::from_rgba(0.498, 0.0, 0.098, 0.04);
    style.whitespace_color = HINT;
    style.indent_guide_color = Color::from_rgba(0.176, 0.176, 0.176, 0.10);
    style.search_match_color = Color::from_rgba(0.5, 0.6, 0.3, 0.25);
    style.search_match_current_color = Color::from_rgba(0.7, 0.3, 0.2, 0.35);
    style.selection_color = Color::from_rgba(0.498, 0.0, 0.098, 0.14);
    style.bracket_match_color = Color::from_rgba(0.176, 0.176, 0.176, 0.12);
    style.ime_preedit_background_color = KRAFT_SAND;
    style.syntax_theme_name = Some("InspiredGitHub");
    style.token_colors = TokenColors {
        string: Some(MOSS_GREEN),
        number: Some(MUJI_RED),
        literal: Some(TERRACOTTA),
        comment: Some(WOOD_ASH),
        punctuation: Some(WOOD_ASH),
        key: Some(SUMI_INK),
    };
    style
}

// ---------------------------------------------------------------------------
// Container styles
// ---------------------------------------------------------------------------

pub fn app_background(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WASHI_CREAM.into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn sidebar_background(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn hairline_fill(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(DIVIDER_CLAY.into()),
        ..Default::default()
    }
}

pub fn badge(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(WOOD_ASH),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn blob_pill(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn error_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0xFB, 0xF3, 0xF1).into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: TERRACOTTA,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn modal_backdrop(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgba(0.176, 0.176, 0.176, 0.32).into()),
        ..Default::default()
    }
}

pub fn modal_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: 1.0,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn connection_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn toast_style(success: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: if success { MOSS_GREEN } else { TERRACOTTA },
            width: 1.0,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn accent_fill(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(MUJI_RED.into()),
        ..Default::default()
    }
}

pub fn tab_strip_background(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn tab_surface(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(
            if active {
                WASHI_CREAM
            } else {
                Color::TRANSPARENT
            }
            .into(),
        ),
        text_color: Some(if active { SUMI_INK } else { WOOD_ASH }),
        border: Border {
            color: if active {
                DIVIDER_CLAY
            } else {
                Color::TRANSPARENT
            },
            width: if active { HAIRLINE } else { 0.0 },
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn tab_item_button(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let background = match status {
        button::Status::Hovered if !active => Some(Color::from_rgba(1.0, 1.0, 1.0, 0.45).into()),
        button::Status::Pressed => Some(DIVIDER_CLAY.into()),
        _ => None,
    };

    button::Style {
        background,
        text_color: if active { SUMI_INK } else { WOOD_ASH },
        border: Border::default(),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn status_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(WOOD_ASH),
        ..Default::default()
    }
}

pub fn skeleton_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(DIVIDER_CLAY.into()),
        border: Border {
            color: DIVIDER_CLAY,
            width: 0.0,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn offline_banner(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0xFB, 0xF3, 0xF1).into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn filter_bar_background(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn table_row_selected(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0xFA, 0xF2, 0xF3).into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

pub fn table_cell_selected(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(0xFA, 0xF2, 0xF3).into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: MUJI_RED,
            width: 1.0,
            radius: 2.0.into(),
        },
        ..Default::default()
    }
}

pub fn sql_preview(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_surface(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        border: Border {
            color: DIVIDER_CLAY,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_header_cell(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(KRAFT_SAND.into()),
        text_color: Some(WOOD_ASH),
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(SUMI_INK.into()),
        text_color: Some(WHITE),
        border: Border {
            color: SUMI_INK,
            width: 1.0,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn active_badge(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(MUJI_RED.into()),
        text_color: Some(WHITE),
        border: Border {
            color: MUJI_RED,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_cell(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(WHITE.into()),
        text_color: Some(SUMI_INK),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Input styles
// ---------------------------------------------------------------------------

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (background, border_color, border_width) = match status {
        text_input::Status::Focused { .. } => (WHITE, MUJI_RED, 1.0),
        text_input::Status::Hovered => (WHITE, Color::from_rgb8(0xD3, 0xCE, 0xC6), HAIRLINE),
        text_input::Status::Disabled => (KRAFT_SAND, DIVIDER_CLAY, HAIRLINE),
        text_input::Status::Active => (WHITE, DIVIDER_CLAY, HAIRLINE),
    };

    text_input::Style {
        background: Background::Color(background),
        border: Border {
            color: border_color,
            width: border_width,
            radius: RADIUS.into(),
        },
        icon: WOOD_ASH,
        placeholder: HINT,
        value: SUMI_INK,
        selection: Color::from_rgba(0.498, 0.0, 0.098, 0.20),
    }
}

pub fn search_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = input_style(theme, status);
    if !matches!(status, text_input::Status::Focused { .. }) {
        style.background = Background::Color(KRAFT_SAND);
    }
    style
}

// ---------------------------------------------------------------------------
// Button styles
// ---------------------------------------------------------------------------

fn no_shadow() -> Shadow {
    Shadow::default()
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (Color::from_rgb8(0x66, 0x00, 0x14), WHITE),
        button::Status::Pressed => (Color::from_rgb8(0x50, 0x00, 0x10), WHITE),
        button::Status::Disabled => (DIVIDER_CLAY, WOOD_ASH),
        button::Status::Active => (MUJI_RED, WHITE),
    };

    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: border::rounded(RADIUS),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn ghost_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (Some(KRAFT_SAND.into()), SUMI_INK),
        button::Status::Pressed => (Some(DIVIDER_CLAY.into()), SUMI_INK),
        button::Status::Disabled => (None, HINT),
        button::Status::Active => (None, WOOD_ASH),
    };

    button::Style {
        background,
        text_color,
        border: border::rounded(RADIUS),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn tab_button(_theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let (background, text_color) = if active {
        (Some(WASHI_CREAM.into()), SUMI_INK)
    } else {
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                (Some(Color::from_rgba(1.0, 1.0, 1.0, 0.55).into()), SUMI_INK)
            }
            _ => (None, WOOD_ASH),
        }
    };

    button::Style {
        background,
        text_color,
        border: Border {
            color: if active {
                DIVIDER_CLAY
            } else {
                Color::TRANSPARENT
            },
            width: if active { HAIRLINE } else { 0.0 },
            radius: RADIUS.into(),
        },
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn table_header_button(_theme: &Theme, status: button::Status) -> button::Style {
    let text_color = match status {
        button::Status::Hovered | button::Status::Pressed => SUMI_INK,
        _ => WOOD_ASH,
    };

    button::Style {
        background: None,
        text_color,
        border: Border::default(),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn sidebar_item(_theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let (background, text_color) = if selected {
        (Some(WHITE.into()), SUMI_INK)
    } else {
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                (Some(Color::from_rgba(1.0, 1.0, 1.0, 0.5).into()), SUMI_INK)
            }
            _ => (None, SUMI_INK),
        }
    };

    button::Style {
        background,
        text_color,
        border: Border::default(),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn outline_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color, border_color) = match status {
        button::Status::Hovered => (KRAFT_SAND, SUMI_INK, DIVIDER_CLAY),
        button::Status::Pressed => (DIVIDER_CLAY, SUMI_INK, DIVIDER_CLAY),
        button::Status::Disabled => (WHITE, HINT, DIVIDER_CLAY),
        button::Status::Active => (WHITE, SUMI_INK, DIVIDER_CLAY),
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border_color,
            width: HAIRLINE,
            radius: RADIUS.into(),
        },
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn danger_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (Color::from_rgb8(0x8F, 0x54, 0x4D), WHITE),
        button::Status::Pressed => (Color::from_rgb8(0x7A, 0x45, 0x3F), WHITE),
        button::Status::Disabled => (DIVIDER_CLAY, WOOD_ASH),
        button::Status::Active => (TERRACOTTA, WHITE),
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: border::rounded(RADIUS),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn card_open_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (Some(KRAFT_SAND.into()), SUMI_INK),
        button::Status::Pressed => (Some(DIVIDER_CLAY.into()), SUMI_INK),
        button::Status::Disabled => (None, WOOD_ASH),
        button::Status::Active => (None, SUMI_INK),
    };

    button::Style {
        background,
        text_color,
        border: border::rounded(RADIUS),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn checkbox_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (background, border_color, text_color) = if selected {
            (MUJI_RED, MUJI_RED, WHITE)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    (KRAFT_SAND, WOOD_ASH, SUMI_INK)
                }
                button::Status::Disabled => (KRAFT_SAND, DIVIDER_CLAY, HINT),
                button::Status::Active => (WHITE, Color::from_rgb8(0xD3, 0xCE, 0xC6), SUMI_INK),
            }
        };

        button::Style {
            background: Some(background.into()),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 2.0.into(),
            },
            shadow: no_shadow(),
            snap: true,
        }
    }
}

pub fn pick_list_style(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let (background, border_color, border_width) = match status {
        pick_list::Status::Opened { .. } => (WHITE, MUJI_RED, 1.0),
        pick_list::Status::Hovered => (WHITE, Color::from_rgb8(0xD3, 0xCE, 0xC6), HAIRLINE),
        pick_list::Status::Active => (WHITE, DIVIDER_CLAY, HAIRLINE),
    };

    pick_list::Style {
        text_color: SUMI_INK,
        placeholder_color: HINT,
        handle_color: WOOD_ASH,
        background: Background::Color(background),
        border: Border {
            color: border_color,
            width: border_width,
            radius: RADIUS.into(),
        },
    }
}

pub fn pick_list_menu_style(_theme: &Theme) -> menu::Style {
    menu::Style {
        background: WHITE.into(),
        border: Border {
            color: DIVIDER_CLAY,
            width: 1.0,
            radius: RADIUS.into(),
        },
        text_color: SUMI_INK,
        selected_text_color: WHITE,
        selected_background: MUJI_RED.into(),
        shadow: no_shadow(),
    }
}
