#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    if let Some(argument) = std::env::args().nth(1) {
        let destination = match argument.as_str() {
            "--web-player" => Some(spotify_rust_port::web_player::Destination::Player),
            "--spicetify" => Some(spotify_rust_port::web_player::Destination::Dashboard),
            _ => None,
        };
        if let Some(destination) = destination {
            let config = spotify_rust_port::config::Config::load().unwrap_or_default();
            if let Err(error) =
                spotify_rust_port::web_player::launch(&config.web_browser, destination)
            {
                eprintln!("{error:#}");
                std::process::exit(1);
            }
            return Ok(());
        }
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Resonance · Rust Music",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(spotify_rust_port::app::MusicApp::new(cc)))
        }),
    )
}
