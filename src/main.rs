// mod app;
// mod formatter;
// mod lang;
// mod slate_vcs;
// mod toolchain;
// mod ui;
// mod vcs;
// mod workspace;
mod app;
mod diagnostics;
mod doc;
mod editor;
mod formatter;
mod highlight;
mod lang;
mod panels;
mod runner;
mod search;
mod slate_vcs;
mod theme;
mod toolchain;
mod ui;
mod vcs;
mod workspace;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Slate")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Slate",
        options,
        Box::new(|cc| Box::new(app::SlateApp::new(cc))),
    )
}
