//! Native OS menu bar via `muda` (Stage 2, D25) — macOS only for now.
//!
//! On macOS the OS menu bar (app menu + File/Edit/View/Help) replaces the
//! in-window strip (`ui/menu.rs`), which stays as the `cfg` fallback on
//! Windows/Linux until native menus are verified there (Stage 11).
//!
//! Events are polled from `muda`'s receiver on an Iced subscription and
//! dispatched as the existing `Message::MenuItem(..)`, exactly like clicks
//! in the in-window dropdowns. Menu items with a `muda` accelerator are
//! owned by the menu system (macOS handles the key equivalent before the
//! key reaches the window), so `app.rs` must not also bind them — see
//! [`owns_primary_shortcut`]. The one deliberate exception is Copy: it has
//! no accelerator so Cmd/Ctrl+C keeps reaching text inputs and the SQL
//! editor first (their own copy/bold/etc. bindings win while typing), and
//! only falls through to the table-copy shortcut when nothing consumed it.

#[cfg(target_os = "macos")]
use iced::stream;
use iced::Subscription;

use crate::app::{MenuItem, Message};

/// True where the native menu is installed and the in-window strip is hidden.
pub const ENABLED: bool = cfg!(target_os = "macos");

/// One native menu entry. `accelerator` is the lower-case primary-modifier
/// key (`'t'` = Cmd+T on macOS), or `None` for an accelerator-less item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemSpec {
    pub item: MenuItem,
    pub id: &'static str,
    pub label: &'static str,
    pub accelerator: Option<char>,
}

/// Every native entry, in menu order. About appears twice (app menu and
/// Help menu, per macOS convention) under two ids mapping to one item.
pub const ITEMS: &[ItemSpec] = &[
    // App menu (title is replaced by the app name on macOS).
    ItemSpec {
        item: MenuItem::About,
        id: "about",
        label: "About Grid",
        accelerator: None,
    },
    ItemSpec {
        item: MenuItem::Quit,
        id: "quit",
        label: "Quit Grid",
        accelerator: Some('q'),
    },
    // File
    ItemSpec {
        item: MenuItem::NewQuery,
        id: "new_query",
        label: "New Query Tab",
        accelerator: Some('t'),
    },
    ItemSpec {
        item: MenuItem::CloseTab,
        id: "close_tab",
        label: "Close Tab",
        accelerator: Some('w'),
    },
    ItemSpec {
        item: MenuItem::Refresh,
        id: "refresh",
        label: "Refresh",
        accelerator: Some('r'),
    },
    ItemSpec {
        item: MenuItem::BackToConnections,
        id: "back_to_connections",
        label: "Back to Connections",
        accelerator: None,
    },
    // Edit
    ItemSpec {
        item: MenuItem::Copy,
        id: "copy",
        label: "Copy",
        // No accelerator on purpose: Cmd+C must keep reaching focused
        // text inputs / the SQL editor first (see module docs).
        accelerator: None,
    },
    ItemSpec {
        item: MenuItem::FocusSchemaSearch,
        id: "focus_schema_search",
        label: "Focus Schema Search",
        accelerator: Some('f'),
    },
    // View
    ItemSpec {
        item: MenuItem::ToggleSidebar,
        id: "toggle_sidebar",
        label: "Toggle Sidebar",
        accelerator: Some('b'),
    },
    ItemSpec {
        item: MenuItem::ToggleMaximize,
        id: "toggle_maximize",
        label: "Toggle Maximize",
        accelerator: None,
    },
    // Help
    ItemSpec {
        item: MenuItem::About,
        id: "about_help",
        label: "About Grid",
        accelerator: None,
    },
];

/// Map a `muda` menu id back to the existing handler item.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn item_for_id(id: &str) -> Option<MenuItem> {
    ITEMS
        .iter()
        .find(|spec| spec.id == id)
        .map(|spec| spec.item)
}

/// First spec for an item (About's app-menu entry).
#[cfg(target_os = "macos")]
fn spec_for(item: MenuItem) -> &'static ItemSpec {
    ITEMS
        .iter()
        .find(|spec| spec.item == item)
        .expect("every MenuItem has a native spec")
}

/// True when the native menu owns this primary-modifier letter on macOS.
/// `app.rs` uses this to avoid binding the same shortcut twice.
pub fn owns_primary_shortcut(character: char) -> bool {
    ITEMS.iter().any(|spec| {
        spec.accelerator
            .is_some_and(|key| key.eq_ignore_ascii_case(&character))
    })
}

/// Build and install the macOS app menu. Must run on the main thread;
/// called once from the first `WindowOpened` update (installing before
/// the event loop exists lets winit replace the main menu). Idempotent.
/// No-op on other platforms (fallback strip).
// On non-macOS the early return below is the last statement (the install
// call is cfg'd out), which clippy flags as needless there.
#[cfg_attr(not(target_os = "macos"), allow(clippy::needless_return))]
pub fn install() {
    use std::sync::atomic::{AtomicBool, Ordering};

    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(target_os = "macos")]
    macos::install();
}

#[cfg(target_os = "macos")]
mod macos {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuItem as MudaItem, Submenu};

    use super::{spec_for, ItemSpec, ITEMS};
    use crate::app::MenuItem;

    fn code_for(key: char) -> Code {
        match key.to_ascii_lowercase() {
            'b' => Code::KeyB,
            'f' => Code::KeyF,
            'q' => Code::KeyQ,
            'r' => Code::KeyR,
            't' => Code::KeyT,
            'w' => Code::KeyW,
            _ => Code::KeyC,
        }
    }

    fn accelerator(spec: &ItemSpec) -> Option<Accelerator> {
        // SUPER is Cmd on macOS.
        spec.accelerator
            .map(|key| Accelerator::new(Some(Modifiers::SUPER), code_for(key)))
    }

    fn item(spec: &ItemSpec) -> MudaItem {
        MudaItem::with_id(spec.id, spec.label, true, accelerator(spec))
    }

    fn entry(menu_item: MenuItem) -> MudaItem {
        item(spec_for(menu_item))
    }

    pub fn install() {
        let app_menu = Submenu::with_items(
            "Grid",
            true,
            &[
                &entry(MenuItem::About),
                &muda::PredefinedMenuItem::separator(),
                &entry(MenuItem::Quit),
            ],
        )
        .expect("app submenu");
        let file_menu = Submenu::with_items(
            "File",
            true,
            &[
                &entry(MenuItem::NewQuery),
                &entry(MenuItem::CloseTab),
                &entry(MenuItem::Refresh),
                &muda::PredefinedMenuItem::separator(),
                &entry(MenuItem::BackToConnections),
            ],
        )
        .expect("file submenu");
        let edit_menu = Submenu::with_items(
            "Edit",
            true,
            &[
                &entry(MenuItem::Copy),
                &muda::PredefinedMenuItem::separator(),
                &entry(MenuItem::FocusSchemaSearch),
            ],
        )
        .expect("edit submenu");
        let view_menu = Submenu::with_items(
            "View",
            true,
            &[
                &entry(MenuItem::ToggleSidebar),
                &entry(MenuItem::ToggleMaximize),
            ],
        )
        .expect("view submenu");
        // Help > About uses its own id so menu ids stay unique.
        let help_about = ITEMS
            .iter()
            .find(|spec| spec.id == "about_help")
            .expect("help about spec");
        let help_menu =
            Submenu::with_items("Help", true, &[&item(help_about)]).expect("help submenu");

        let menu = Menu::new();
        for submenu in [&app_menu, &file_menu, &edit_menu, &view_menu, &help_menu] {
            menu.append(submenu).expect("append submenu");
        }
        menu.init_for_nsapp();
        // The NSMenu must outlive the app; leaking the root handle keeps
        // the whole menu tree alive for the process lifetime.
        Box::leak(Box::new(menu));
    }
}

/// Poll `muda` events into Iced messages. `Subscription::none()` elsewhere.
pub fn subscription() -> Subscription<Message> {
    #[cfg(target_os = "macos")]
    {
        Subscription::run(native_menu_events)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Subscription::none()
    }
}

#[cfg(target_os = "macos")]
fn native_menu_events() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::SinkExt;

    stream::channel(16, async move |mut output| loop {
        if let Ok(event) = muda::MenuEvent::receiver().try_recv() {
            if let Some(item) = item_for_id(&event.id.0) {
                let _ = output.send(Message::MenuItem(item)).await;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_roundtrip() {
        let ids: HashSet<&str> = ITEMS.iter().map(|spec| spec.id).collect();
        assert_eq!(ids.len(), ITEMS.len());
        for spec in ITEMS {
            assert_eq!(item_for_id(spec.id), Some(spec.item), "id {}", spec.id);
        }
        assert_eq!(item_for_id("nope"), None);
        assert_eq!(item_for_id("about"), Some(MenuItem::About));
        assert_eq!(item_for_id("about_help"), Some(MenuItem::About));
    }

    #[test]
    fn accelerators_are_unique() {
        let keys: Vec<char> = ITEMS.iter().filter_map(|spec| spec.accelerator).collect();
        let unique: HashSet<char> = keys.iter().copied().collect();
        assert_eq!(
            keys.len(),
            unique.len(),
            "duplicate accelerator in {keys:?}"
        );
        assert!(keys.contains(&'t') && keys.contains(&'w') && keys.contains(&'q'));
    }

    #[test]
    fn copy_keeps_no_accelerator() {
        // Cmd+C stays with Iced/text inputs so editor copy keeps working.
        let copy = ITEMS
            .iter()
            .find(|spec| spec.item == MenuItem::Copy)
            .unwrap();
        assert_eq!(copy.accelerator, None);
        assert!(!owns_primary_shortcut('c'));
        assert!(owns_primary_shortcut('T'));
        assert!(owns_primary_shortcut('q'));
    }

    #[test]
    fn every_menu_item_has_a_spec() {
        for item in [
            MenuItem::NewQuery,
            MenuItem::CloseTab,
            MenuItem::Refresh,
            MenuItem::BackToConnections,
            MenuItem::Quit,
            MenuItem::Copy,
            MenuItem::FocusSchemaSearch,
            MenuItem::ToggleSidebar,
            MenuItem::ToggleMaximize,
            MenuItem::About,
        ] {
            assert!(ITEMS.iter().any(|spec| spec.item == item), "{item:?}");
        }
    }
}
