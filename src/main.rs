//! Starts Ruta: it watches the config file, restores the windows and runs the app, or runs the
//! shell host or prints its protocol version when the arguments ask for it. This file is in
//! the shell.

// A release of ruta.exe opens no console window next to its own. A debug build keeps the
// console, so `cargo run` on Windows shows a panic.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::{App, AppContext};
use ruta::{config, settings};

fn main() {
    if let Some(socket) = ruta::shell_host::socket_in_args(std::env::args_os().skip(1)) {
        if let Err(error) = ruta::shell_host::run(&socket) {
            eprintln!("ruta: the shell host stopped: {error:#}");
            std::process::exit(1);
        }
        return;
    }
    if ruta::shell_host::asks_for_version(std::env::args_os().skip(1)) {
        ruta::shell_host::print_version();
        return;
    }
    let application = gpui_platform::application();
    application.on_reopen(ruta::windows::reopen);
    application.run(|cx: &mut App| {
        ruta::kit::init(cx);
        ruta::bench::record_when_asked(cx);
        // install.ps1 renames a running ruta.exe to ruta.exe.old, and only a launch after the
        // update can delete it (docs/design.md, Updates).
        if cfg!(windows) {
            cx.background_spawn(async { ruta::old_program::remove_beside_program() })
                .detach();
        }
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
