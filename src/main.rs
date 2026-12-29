// Debug builds keep a console for diagnostics. Release builds can redirect stderr to a file.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() -> eframe::Result {
    let started = std::time::Instant::now();
    let debug = std::env::var_os("WINTRACE_DEBUG").is_some();
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(if debug {
            tracing::Level::DEBUG
        } else {
            tracing::Level::WARN
        })
        .without_time()
        .init();
    let config = rustyevents::indexer::IndexConfig::from_env();
    let preferences = ui::Preferences::load(&ui::Preferences::path(&config));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(preferences.window.unwrap_or([1280.0, 800.0]))
            .with_icon(ui::window_icon())
            .with_maximized(preferences.maximized)
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "RustyEvents",
        options,
        Box::new(|cc| {
            Ok(Box::new(ui::RustyEvents::new(
                cc,
                started,
                config,
                preferences,
            )?))
        }),
    )
}

#[cfg(not(windows))]
fn main() {
    eprintln!("RustyEvents necesita Windows 10 u 11 de 64 bits.");
    std::process::exit(1);
}
