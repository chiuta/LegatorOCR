// No console window on Windows release builds.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod alloptions;
mod app;
mod bounded;
mod collections;
mod find;
mod handoff;
mod i18n;
mod proof;
mod settings;
mod simple;
mod worker;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    // Optional command-line files/folders to preload: `legatorocr-gui scan1.png scans/`
    // `--reuse` first: hand the files to a window that is already open (see handoff.rs);
    // if there is none, start as usual and become the window that later calls feed.
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let reuse = args.first().is_some_and(|a| a == "--reuse");
    if reuse {
        args.remove(0);
    }
    let files: Vec<PathBuf> = args.into_iter().map(PathBuf::from).collect();
    if reuse && handoff::forward(&files) {
        return Ok(());
    }
    handoff::start_heartbeat();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LegatorOCR")
            .with_inner_size([1360.0, 860.0])
            .with_maximized(true)
            .with_min_inner_size([980.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "LegatorOCR",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, files)))),
    )
}
