//! Starts Ruta: it watches the config file, restores the windows and runs the app. This file is
//! in the shell.

use gpui::App;
use ruta::{config, settings};

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        ruta::kit::init(cx);
        // macOS and Windows have a system dialog that answers to the keyboard.
        if cfg!(target_os = "linux") {
            ruta::confirmation_view::install(cx);
        }
        settings::watch(
            config::path(),
            |cx| {
                ruta::windows::start(cx);
                cx.activate(true);
            },
            cx,
        );
    });
}
