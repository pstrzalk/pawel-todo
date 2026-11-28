mod app;
mod backup;
mod macos;
mod model;
mod store;
mod system;
mod theme;

fn main() -> eframe::Result {
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    let viewport = egui::ViewportBuilder::default()
        .with_title("pawel-todo")
        .with_app_id("pl.pawel.todo")
        .with_inner_size([1320.0, 840.0])
        .with_min_inner_size([760.0, 480.0])
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_titlebar_buttons_shown(false)
        .with_fullsize_content_view(true)
        .with_window_level(egui::WindowLevel::AlwaysOnTop);

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "pawel-todo",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, start_hidden)))),
    )
}
