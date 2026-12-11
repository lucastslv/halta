//! Reflap GUI — Desktop Turing Machine Editor & Simulator powered by GPUI.

mod canvas;
mod state;
mod theme;
mod views;

use std::path::PathBuf;

use gpui_kit::*;

use crate::state::document::DocumentModel;
use crate::views::app::{ReflapApp, bind_keys};

fn load_initial_document() -> DocumentModel {
    if let Some(arg) = std::env::args().nth(1) {
        let path = PathBuf::from(arg);
        match DocumentModel::load_file(&path) {
            Ok(doc) => return doc,
            Err(err) => {
                eprintln!(
                    "warning: failed to load '{}': {err}; starting with an empty machine",
                    path.display()
                );
            }
        }
    }
    DocumentModel::new_empty(1)
}

fn main() {
    let initial_doc = load_initial_document();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply_academic_light_theme(cx);
            bind_keys(cx);

            let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Reflap — Simulador de Máquinas de Turing".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(860.0), px(580.0))),
                ..Default::default()
            };

            let doc = initial_doc.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| ReflapApp::new(doc, window, cx))
            })
            .detach();
            cx.activate(true);
        });
}
