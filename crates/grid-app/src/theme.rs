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

/// Name of the shipped light theme (Stage 3 resolution key; Stage 8 adds
/// the dark counterpart).
pub const MUJI_LIGHT_NAME: &str = "Muji Light";

/// Design tokens: one field per palette color, plus radius/hairline.
///
/// Resolution mechanism (chosen Stage 3, per D29): named Muji themes.
/// `muji()` builds `MUJI_LIGHT_NAME` ("Muji Light") and Stage 8 adds a
/// "Muji Dark" theme; `Tokens::for_theme` dispatches on `&Theme`
/// (by palette identity). Until the dark palette lands, every theme
/// resolves to `LIGHT`, preserving the previous theme-agnostic styles
/// exactly.
///
/// Every opaque color used in this module is a field here. Translucent
/// overlays (alpha washes, editor highlights) intentionally keep their
/// exact float literals for now; Stage 8 assigns them dark values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub washi_cream: Color,
    pub kraft_sand: Color,
    pub sumi_ink: Color,
    pub wood_ash: Color,
    pub muji_red: Color,
    pub moss_green: Color,
    pub terracotta: Color,
    pub divider_clay: Color,
    pub white: Color,
    pub hint: Color,
    /// Error/offline surface (error card, offline banner).
    pub error_surface: Color,
    /// Selected table row/cell surface.
    pub selected_surface: Color,
    /// Input/pick-list border on hover (and checkbox active border).
    pub border_hover: Color,
    pub primary_hover: Color,
    pub primary_pressed: Color,
    pub danger_hover: Color,
    pub danger_pressed: Color,
    pub radius: f32,
    pub hairline: f32,
}

impl Tokens {
    /// Light tokens: exactly the pre-Stage-3 palette (zero visual change).
    pub const LIGHT: Self = Self {
        washi_cream: Color::from_rgb8(0xFA, 0xF8, 0xF5),
        kraft_sand: Color::from_rgb8(0xF3, 0xEF, 0xE9),
        sumi_ink: Color::from_rgb8(0x2D, 0x2D, 0x2D),
        wood_ash: Color::from_rgb8(0x73, 0x72, 0x6F),
        muji_red: Color::from_rgb8(0x7F, 0x00, 0x19),
        moss_green: Color::from_rgb8(0x5A, 0x6B, 0x5C),
        terracotta: Color::from_rgb8(0xAC, 0x6B, 0x62),
        divider_clay: Color::from_rgb8(0xE8, 0xE5, 0xDF),
        white: Color::from_rgb8(0xFF, 0xFF, 0xFF),
        hint: Color::from_rgb8(0xC4, 0xC2, 0xBC),
        error_surface: Color::from_rgb8(0xFB, 0xF3, 0xF1),
        selected_surface: Color::from_rgb8(0xFA, 0xF2, 0xF3),
        border_hover: Color::from_rgb8(0xD3, 0xCE, 0xC6),
        primary_hover: Color::from_rgb8(0x66, 0x00, 0x14),
        primary_pressed: Color::from_rgb8(0x50, 0x00, 0x10),
        danger_hover: Color::from_rgb8(0x8F, 0x54, 0x4D),
        danger_pressed: Color::from_rgb8(0x7A, 0x45, 0x3F),
        radius: 4.0,
        hairline: 0.5,
    };

    /// Resolve tokens for a theme. Stage 3 ships only `LIGHT`: any theme
    /// (including built-in fallbacks) resolves to it, as styles did
    /// before. Stage 8 adds the "Muji Dark" palette arm returning `DARK`.
    pub fn for_theme(_theme: &Theme) -> &'static Self {
        &Self::LIGHT
    }

    /// Base Iced palette for this token set (used by `muji()`).
    pub const fn palette(&self) -> iced::theme::Palette {
        iced::theme::Palette {
            background: self.washi_cream,
            text: self.sumi_ink,
            primary: self.muji_red,
            success: self.moss_green,
            warning: self.terracotta,
            danger: self.terracotta,
        }
    }
}

/// Legacy light constants, kept for `ui/` call sites not yet migrated
/// (Stages 4-6 migrate them; Stage 8 removes the remainder). Defined
/// from `Tokens::LIGHT` so there is a single source of truth.
pub const WASHI_CREAM: Color = Tokens::LIGHT.washi_cream;
pub const KRAFT_SAND: Color = Tokens::LIGHT.kraft_sand;
pub const SUMI_INK: Color = Tokens::LIGHT.sumi_ink;
pub const WOOD_ASH: Color = Tokens::LIGHT.wood_ash;
pub const MUJI_RED: Color = Tokens::LIGHT.muji_red;
pub const MOSS_GREEN: Color = Tokens::LIGHT.moss_green;
pub const TERRACOTTA: Color = Tokens::LIGHT.terracotta;
pub const DIVIDER_CLAY: Color = Tokens::LIGHT.divider_clay;
pub const WHITE: Color = Tokens::LIGHT.white;
pub const HINT: Color = Tokens::LIGHT.hint;

pub const RADIUS: f32 = Tokens::LIGHT.radius;
pub const HAIRLINE: f32 = Tokens::LIGHT.hairline;

pub const SANS: Font = Font::with_name("Inter");
pub const SANS_MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..SANS
};
pub const SANS_SEMIBOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..SANS
};
/// Inter italic (same 4.001 build as the other bundled Inter faces;
/// registered in `main.rs`). Used from Stage 6 for italic NULL cells.
pub const SANS_ITALIC: Font = Font {
    style: iced::font::Style::Italic,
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
    let t = &Tokens::LIGHT;
    let base_palette = t.palette();

    Theme::custom_with_fn(MUJI_LIGHT_NAME, base_palette, |p| {
        let mut extended = palette::Extended::generate(p);

        extended.background.base = pair(t.white, t.sumi_ink);
        extended.background.weakest = pair(t.washi_cream, t.sumi_ink);
        extended.background.weaker = pair(t.washi_cream, t.sumi_ink);
        extended.background.weak = pair(t.washi_cream, t.sumi_ink);
        extended.background.neutral = pair(t.kraft_sand, t.sumi_ink);
        extended.background.strong = pair(t.kraft_sand, t.sumi_ink);
        extended.background.stronger = pair(t.divider_clay, t.sumi_ink);
        extended.background.strongest = pair(t.divider_clay, t.sumi_ink);

        extended
    })
}

/// Editor style matching Muji (light card, kraft gutter, muted syntax).
pub fn editor_style(theme: &Theme) -> editor_theme::Style {
    let t = Tokens::for_theme(theme);
    let mut style = editor_theme::from_iced_theme(theme);
    style.background = t.white;
    style.text_color = t.sumi_ink;
    style.gutter_background = t.kraft_sand;
    style.gutter_border = t.divider_clay;
    style.line_number_color = t.wood_ash;
    style.scrollbar_background = t.white;
    style.scroller_color = t.divider_clay;
    style.current_line_highlight = Color::from_rgba(0.498, 0.0, 0.098, 0.04);
    style.whitespace_color = t.hint;
    style.indent_guide_color = Color::from_rgba(0.176, 0.176, 0.176, 0.10);
    style.search_match_color = Color::from_rgba(0.5, 0.6, 0.3, 0.25);
    style.search_match_current_color = Color::from_rgba(0.7, 0.3, 0.2, 0.35);
    style.selection_color = Color::from_rgba(0.498, 0.0, 0.098, 0.14);
    style.bracket_match_color = Color::from_rgba(0.176, 0.176, 0.176, 0.12);
    style.ime_preedit_background_color = t.kraft_sand;
    style.syntax_theme_name = Some("InspiredGitHub");
    style.token_colors = TokenColors {
        string: Some(t.moss_green),
        number: Some(t.muji_red),
        literal: Some(t.terracotta),
        comment: Some(t.wood_ash),
        punctuation: Some(t.wood_ash),
        key: Some(t.sumi_ink),
    };
    style
}

// ---------------------------------------------------------------------------
// Container styles
// ---------------------------------------------------------------------------

pub fn app_background(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.washi_cream.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn sidebar_background(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn card(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.white.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn hairline_fill(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.divider_clay.into()),
        ..Default::default()
    }
}

pub fn badge(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.wood_ash),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn blob_pill(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn error_card(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.error_surface.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.terracotta,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn modal_backdrop(_theme: &Theme) -> container::Style {
    // Alpha-only overlay: no opaque token used (Stage 8 dark scrim).
    container::Style {
        background: Some(Color::from_rgba(0.176, 0.176, 0.176, 0.32).into()),
        ..Default::default()
    }
}

pub fn modal_card(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.white.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: 1.0,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn connection_card(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.white.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn toast_style(success: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let t = Tokens::for_theme(theme);

        container::Style {
            background: Some(t.white.into()),
            text_color: Some(t.sumi_ink),
            border: Border {
                color: if success { t.moss_green } else { t.terracotta },
                width: 1.0,
                radius: t.radius.into(),
            },
            ..Default::default()
        }
    }
}

pub fn accent_fill(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.muji_red.into()),
        ..Default::default()
    }
}

pub fn tab_strip_background(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn tab_surface(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let t = Tokens::for_theme(theme);

        container::Style {
            background: Some(
                if active {
                    t.washi_cream
                } else {
                    Color::TRANSPARENT
                }
                .into(),
            ),
            text_color: Some(if active { t.sumi_ink } else { t.wood_ash }),
            border: Border {
                color: if active {
                    t.divider_clay
                } else {
                    Color::TRANSPARENT
                },
                width: if active { t.hairline } else { 0.0 },
                radius: 0.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn tab_item_button(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let t = Tokens::for_theme(theme);
    let background = match status {
        button::Status::Hovered if !active => Some(Color::from_rgba(1.0, 1.0, 1.0, 0.45).into()),
        button::Status::Pressed => Some(t.divider_clay.into()),
        _ => None,
    };

    button::Style {
        background,
        text_color: if active { t.sumi_ink } else { t.wood_ash },
        border: Border::default(),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn status_bar(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.wood_ash),
        ..Default::default()
    }
}

pub fn skeleton_bar(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.divider_clay.into()),
        border: Border {
            color: t.divider_clay,
            width: 0.0,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn offline_banner(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.error_surface.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn filter_bar_background(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn table_row_selected(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.selected_surface.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

pub fn table_cell_selected(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.selected_surface.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.muji_red,
            width: 1.0,
            radius: 2.0.into(),
        },
        ..Default::default()
    }
}

pub fn sql_preview(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_surface(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.white.into()),
        text_color: Some(t.sumi_ink),
        border: Border {
            color: t.divider_clay,
            width: t.hairline,
            radius: t.radius.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_header_cell(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.kraft_sand.into()),
        text_color: Some(t.wood_ash),
        ..Default::default()
    }
}

pub fn tooltip_box(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.sumi_ink.into()),
        text_color: Some(t.white),
        border: Border {
            color: t.sumi_ink,
            width: 1.0,
            radius: 3.0.into(),
        },
        ..Default::default()
    }
}

pub fn active_badge(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.muji_red.into()),
        text_color: Some(t.white),
        border: Border {
            color: t.muji_red,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn inspector_cell(theme: &Theme) -> container::Style {
    let t = Tokens::for_theme(theme);
    container::Style {
        background: Some(t.white.into()),
        text_color: Some(t.sumi_ink),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Input styles
// ---------------------------------------------------------------------------

pub fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let t = Tokens::for_theme(theme);
    let (background, border_color, border_width) = match status {
        text_input::Status::Focused { .. } => (t.white, t.muji_red, 1.0),
        text_input::Status::Hovered => (t.white, t.border_hover, t.hairline),
        text_input::Status::Disabled => (t.kraft_sand, t.divider_clay, t.hairline),
        text_input::Status::Active => (t.white, t.divider_clay, t.hairline),
    };

    text_input::Style {
        background: Background::Color(background),
        border: Border {
            color: border_color,
            width: border_width,
            radius: t.radius.into(),
        },
        icon: t.wood_ash,
        placeholder: t.hint,
        value: t.sumi_ink,
        selection: Color::from_rgba(0.498, 0.0, 0.098, 0.20),
    }
}

pub fn search_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let t = Tokens::for_theme(theme);
    let mut style = input_style(theme, status);
    if !matches!(status, text_input::Status::Focused { .. }) {
        style.background = Background::Color(t.kraft_sand);
    }
    style
}

// ---------------------------------------------------------------------------
// Button styles
// ---------------------------------------------------------------------------

fn no_shadow() -> Shadow {
    Shadow::default()
}

pub fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => (t.primary_hover, t.white),
        button::Status::Pressed => (t.primary_pressed, t.white),
        button::Status::Disabled => (t.divider_clay, t.wood_ash),
        button::Status::Active => (t.muji_red, t.white),
    };

    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: border::rounded(t.radius),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn ghost_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => (Some(t.kraft_sand.into()), t.sumi_ink),
        button::Status::Pressed => (Some(t.divider_clay.into()), t.sumi_ink),
        button::Status::Disabled => (None, t.hint),
        button::Status::Active => (None, t.wood_ash),
    };

    button::Style {
        background,
        text_color,
        border: border::rounded(t.radius),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn tab_button(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = if active {
        (Some(t.washi_cream.into()), t.sumi_ink)
    } else {
        match status {
            button::Status::Hovered | button::Status::Pressed => (
                Some(Color::from_rgba(1.0, 1.0, 1.0, 0.55).into()),
                t.sumi_ink,
            ),
            _ => (None, t.wood_ash),
        }
    };

    button::Style {
        background,
        text_color,
        border: Border {
            color: if active {
                t.divider_clay
            } else {
                Color::TRANSPARENT
            },
            width: if active { t.hairline } else { 0.0 },
            radius: t.radius.into(),
        },
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn table_header_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let text_color = match status {
        button::Status::Hovered | button::Status::Pressed => t.sumi_ink,
        _ => t.wood_ash,
    };

    button::Style {
        background: None,
        text_color,
        border: Border::default(),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn sidebar_item(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = if selected {
        (Some(t.white.into()), t.sumi_ink)
    } else {
        match status {
            button::Status::Hovered | button::Status::Pressed => (
                Some(Color::from_rgba(1.0, 1.0, 1.0, 0.5).into()),
                t.sumi_ink,
            ),
            _ => (None, t.sumi_ink),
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

pub fn outline_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color, border_color) = match status {
        button::Status::Hovered => (t.kraft_sand, t.sumi_ink, t.divider_clay),
        button::Status::Pressed => (t.divider_clay, t.sumi_ink, t.divider_clay),
        button::Status::Disabled => (t.white, t.hint, t.divider_clay),
        button::Status::Active => (t.white, t.sumi_ink, t.divider_clay),
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border_color,
            width: t.hairline,
            radius: t.radius.into(),
        },
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn danger_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => (t.danger_hover, t.white),
        button::Status::Pressed => (t.danger_pressed, t.white),
        button::Status::Disabled => (t.divider_clay, t.wood_ash),
        button::Status::Active => (t.terracotta, t.white),
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: border::rounded(t.radius),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn card_open_button(theme: &Theme, status: button::Status) -> button::Style {
    let t = Tokens::for_theme(theme);
    let (background, text_color) = match status {
        button::Status::Hovered => (Some(t.kraft_sand.into()), t.sumi_ink),
        button::Status::Pressed => (Some(t.divider_clay.into()), t.sumi_ink),
        button::Status::Disabled => (None, t.wood_ash),
        button::Status::Active => (None, t.sumi_ink),
    };

    button::Style {
        background,
        text_color,
        border: border::rounded(t.radius),
        shadow: no_shadow(),
        snap: true,
    }
}

pub fn checkbox_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = Tokens::for_theme(theme);
        let (background, border_color, text_color) = if selected {
            (t.muji_red, t.muji_red, t.white)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    (t.kraft_sand, t.wood_ash, t.sumi_ink)
                }
                button::Status::Disabled => (t.kraft_sand, t.divider_clay, t.hint),
                button::Status::Active => (t.white, t.border_hover, t.sumi_ink),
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

pub fn pick_list_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let t = Tokens::for_theme(theme);
    let (background, border_color, border_width) = match status {
        pick_list::Status::Opened { .. } => (t.white, t.muji_red, 1.0),
        pick_list::Status::Hovered => (t.white, t.border_hover, t.hairline),
        pick_list::Status::Active => (t.white, t.divider_clay, t.hairline),
    };

    pick_list::Style {
        text_color: t.sumi_ink,
        placeholder_color: t.hint,
        handle_color: t.wood_ash,
        background: Background::Color(background),
        border: Border {
            color: border_color,
            width: border_width,
            radius: t.radius.into(),
        },
    }
}

pub fn pick_list_menu_style(theme: &Theme) -> menu::Style {
    let t = Tokens::for_theme(theme);
    menu::Style {
        background: t.white.into(),
        border: Border {
            color: t.divider_clay,
            width: 1.0,
            radius: t.radius.into(),
        },
        text_color: t.sumi_ink,
        selected_text_color: t.white,
        selected_background: t.muji_red.into(),
        shadow: no_shadow(),
    }
}
