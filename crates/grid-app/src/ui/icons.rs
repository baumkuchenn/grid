//! Inline SVG icons (Stage 1 spike; see `docs/icon-spike.md`).
//!
//! Glyphs are the outlined/filled Material icons vendored under
//! `assets/icons/glyphs/` (Apache-2.0, `LICENSE-material-design-icons.txt`
//! alongside) — the same glyphs Flutter's `Icons.*` used. The whole glyph
//! is tinted with `color`, so callers pass a palette color and dark mode
//! (Stage 8) only changes the argument, never the asset.

use iced::widget::svg::{self, Svg};
use iced::{Color, Element};

use crate::app::Message;

/// One vendored glyph. `*_outlined` files are the Material outlined style
/// (Flutter `Icons.<name>_outlined` / `Icons.<name>_outline`).
// The full Stage 1 inventory set is vendored up front; later parity stages
// consume the remaining variants.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Add,
    ArrowBack,
    ArrowDownward,
    ArrowUpward,
    Check,
    CheckCircle,
    CheckCircleOutlined,
    ChevronLeft,
    ChevronRight,
    Circle,
    Clear,
    Close,
    ContentCopy,
    CopyAll,
    DeleteOutlined,
    DnsOutlined,
    EditNote,
    ErrorOutlined,
    ExpandMore,
    FileDownloadOutlined,
    FilterAltOutlined,
    InfoOutlined,
    Menu,
    MenuOpen,
    MoreHoriz,
    MoreVert,
    PlayArrow,
    Refresh,
    Search,
    TableChartOutlined,
    TerminalOutlined,
}

impl Icon {
    fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Add => include_bytes!("../../../../assets/icons/glyphs/add.svg"),
            Icon::ArrowBack => {
                include_bytes!("../../../../assets/icons/glyphs/arrow_back.svg")
            }
            Icon::ArrowDownward => {
                include_bytes!("../../../../assets/icons/glyphs/arrow_downward.svg")
            }
            Icon::ArrowUpward => {
                include_bytes!("../../../../assets/icons/glyphs/arrow_upward.svg")
            }
            Icon::Check => include_bytes!("../../../../assets/icons/glyphs/check.svg"),
            Icon::CheckCircle => {
                include_bytes!("../../../../assets/icons/glyphs/check_circle.svg")
            }
            Icon::CheckCircleOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/check_circle_outlined.svg")
            }
            Icon::ChevronLeft => {
                include_bytes!("../../../../assets/icons/glyphs/chevron_left.svg")
            }
            Icon::ChevronRight => {
                include_bytes!("../../../../assets/icons/glyphs/chevron_right.svg")
            }
            Icon::Circle => include_bytes!("../../../../assets/icons/glyphs/circle.svg"),
            Icon::Clear => include_bytes!("../../../../assets/icons/glyphs/clear.svg"),
            Icon::Close => include_bytes!("../../../../assets/icons/glyphs/close.svg"),
            Icon::ContentCopy => {
                include_bytes!("../../../../assets/icons/glyphs/content_copy.svg")
            }
            Icon::CopyAll => include_bytes!("../../../../assets/icons/glyphs/copy_all.svg"),
            Icon::DeleteOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/delete_outlined.svg")
            }
            Icon::DnsOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/dns_outlined.svg")
            }
            Icon::EditNote => include_bytes!("../../../../assets/icons/glyphs/edit_note.svg"),
            Icon::ErrorOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/error_outlined.svg")
            }
            Icon::ExpandMore => {
                include_bytes!("../../../../assets/icons/glyphs/expand_more.svg")
            }
            Icon::FileDownloadOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/file_download_outlined.svg")
            }
            Icon::FilterAltOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/filter_alt_outlined.svg")
            }
            Icon::InfoOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/info_outlined.svg")
            }
            Icon::Menu => include_bytes!("../../../../assets/icons/glyphs/menu.svg"),
            Icon::MenuOpen => include_bytes!("../../../../assets/icons/glyphs/menu_open.svg"),
            Icon::MoreHoriz => include_bytes!("../../../../assets/icons/glyphs/more_horiz.svg"),
            Icon::MoreVert => include_bytes!("../../../../assets/icons/glyphs/more_vert.svg"),
            Icon::PlayArrow => include_bytes!("../../../../assets/icons/glyphs/play_arrow.svg"),
            Icon::Refresh => include_bytes!("../../../../assets/icons/glyphs/refresh.svg"),
            Icon::Search => include_bytes!("../../../../assets/icons/glyphs/search.svg"),
            Icon::TableChartOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/table_chart_outlined.svg")
            }
            Icon::TerminalOutlined => {
                include_bytes!("../../../../assets/icons/glyphs/terminal_outlined.svg")
            }
        }
    }
}

/// A tinted inline-SVG icon of `size`×`size` px.
pub fn icon(name: Icon, size: f32, color: Color) -> Element<'static, Message> {
    Svg::new(svg::Handle::from_memory(name.bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_constructs() {
        let all = [
            Icon::Add,
            Icon::ArrowBack,
            Icon::ArrowDownward,
            Icon::ArrowUpward,
            Icon::Check,
            Icon::CheckCircle,
            Icon::CheckCircleOutlined,
            Icon::ChevronLeft,
            Icon::ChevronRight,
            Icon::Circle,
            Icon::Clear,
            Icon::Close,
            Icon::ContentCopy,
            Icon::CopyAll,
            Icon::DeleteOutlined,
            Icon::DnsOutlined,
            Icon::EditNote,
            Icon::ErrorOutlined,
            Icon::ExpandMore,
            Icon::FileDownloadOutlined,
            Icon::FilterAltOutlined,
            Icon::InfoOutlined,
            Icon::Menu,
            Icon::MenuOpen,
            Icon::MoreHoriz,
            Icon::MoreVert,
            Icon::PlayArrow,
            Icon::Refresh,
            Icon::Search,
            Icon::TableChartOutlined,
            Icon::TerminalOutlined,
        ];
        for glyph in all {
            let _ = icon(glyph, 16.0, Color::BLACK);
        }
    }
}
