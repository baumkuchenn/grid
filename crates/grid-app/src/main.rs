#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod state;
mod theme;
mod ui;

use iced::window;
use iced::Size;

use state::settings::AppSettings;

fn main() -> iced::Result {
    app::PROCESS_START.set(std::time::Instant::now()).ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "grid_app=info".into()),
        )
        .with_target(false)
        .compact()
        .init();

    // The native menu (macOS, Stage 2/D25) is installed from the first
    // WindowOpened update; see ui::native_menu::install.

    // Restore the last window size/maximized state (Phase 7). Defaults keep
    // the original 1280x800 maximized launch when no settings file exists.
    let settings = AppSettings::load_default();

    iced::application(app::GridApp::new, app::GridApp::update, app::GridApp::view)
        .title("Grid")
        .theme(app::GridApp::theme)
        .subscription(app::GridApp::subscription)
        .default_font(theme::SANS)
        .font(include_bytes!("../../../assets/fonts/Inter-Regular.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/Inter-Medium.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/Inter-Italic.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf").as_slice())
        .font(include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf").as_slice())
        .window(window::Settings {
            size: Size::new(settings.window.width, settings.window.height),
            min_size: Some(Size::new(960.0, 600.0)),
            maximized: settings.window.maximized,
            ..Default::default()
        })
        .run()
}
