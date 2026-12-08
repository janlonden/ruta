//! Makes the stills of the README and the site: one PNG per feature, in light and in dark
//! mode, at scale 2. It drives a window with zsh in a sample repo the way a person would, and
//! writes each still into the folder in `RUTA_SHOTS`. `site/shots.sh` runs it with `HOME` in a
//! scratch folder, so the toolbar shows the sample repo as `~/code/lantern`, and then draws the
//! window frame around each still.
//!
//!     site/shots.sh

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    Point, point,
};

use super::*;
use crate::grid::Direction;
use crate::look::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, SIDEBAR_WIDTH, TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT,
};
use crate::shell_program::Shell;
use crate::status::Mark;

mod gif;

/// How long a wait for a shell or git may take before the run fails. A still is worth more
/// than a fast failure, so it is longer than the window tests' wait.
const PATIENCE: Duration = Duration::from_secs(20);

struct Shots {
    cx: HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    out: PathBuf,
    /// Lines of `pointer.tsv`: a still's name and where the compose step draws the pointer.
    pointer: String,
}

impl Shots {
    /// Writes the still `name` in the light and in the dark mode, as `<name>-light.png` and
    /// `<name>-dark.png`, and leaves the window dark.
    fn shoot(&mut self, name: &str) {
        for dark in [false, true] {
            follow_appearance(&mut self.cx, self.window, appearance(dark));
            // The preview's syntax highlighting follows the mode in the background.
            self.settle(300);
            repaint(&mut self.cx, self.window);
            let mode = if dark { "dark" } else { "light" };
            screenshot(&mut self.cx, self.window)
                .save(self.out.join(format!("{name}-{mode}.png")))
                .unwrap();
        }
    }

    /// Runs the app for `ms` of wall-clock time, so shells and git can answer, with the app's
    /// clock moving too.
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.cx.advance_clock(FOLDER_INTERVAL);
            self.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait(&mut self, what: &str, condition: impl Fn(&RutaWindow, &App) -> bool) {
        let start = Instant::now();
        while !self
            .window
            .read_with(&self.cx, |this, cx| condition(this, cx))
            .unwrap()
        {
            assert!(start.elapsed() < PATIENCE, "timed out: {what}");
            self.settle(20);
        }
        repaint(&mut self.cx, self.window);
    }

    /// Presses each of the space-separated keys, as the macOS defaults name them.
    fn keys(&mut self, keys: &str) {
        for key in crate::test_keys(keys).split(' ') {
            // `Keystroke::parse` takes a `&'static str`.
            let key: &'static str = Box::leak(key.to_string().into_boxed_str());
            let keystroke = Keystroke::parse(key).unwrap_or_else(|_| panic!("bad key {key}"));
            self.cx
                .update_window(self.window.into(), |_, window, cx| {
                    window.dispatch_keystroke(keystroke, cx);
                })
                .unwrap();
            self.cx.run_until_parked();
        }
    }

    /// Types `text` into the field that has the keyboard, such as the file search's query.
    fn type_field(&mut self, text: &str) {
        for char in text.chars() {
            let key = char.to_string();
            let keystroke = Keystroke {
                modifiers: Modifiers::default(),
                key: key.clone(),
                key_char: Some(key),
            };
            self.cx
                .update_window(self.window.into(), |_, window, cx| {
                    window.dispatch_keystroke(keystroke, cx);
                })
                .unwrap();
            self.cx.run_until_parked();
        }
    }

    fn mouse(&mut self, event: PlatformInput) {
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn focused(&self) -> TerminalId {
        self.window
            .read_with(&self.cx, |this, _| this.arrangement().focused().unwrap())
            .unwrap()
    }

    fn rect(&self, id: TerminalId) -> Rect {
        self.window
            .read_with(&self.cx, |this, _| {
                this.arrangement()
                    .shown()
                    .find(|&(shown, _)| shown == id)
                    .unwrap()
                    .1
            })
            .unwrap()
    }

    /// Moves the focus to terminal `id` with the focus keys, one neighbour at a time.
    fn focus(&mut self, id: TerminalId) {
        for _ in 0..8 {
            let from = self.rect(self.focused());
            if self.focused() == id {
                return;
            }
            let to = self.rect(id);
            let key = match direction(from, to) {
                Direction::Left => "cmd-alt-left",
                Direction::Right => "cmd-alt-right",
                Direction::Up => "cmd-alt-up",
                Direction::Down => "cmd-alt-down",
            };
            self.keys(key);
        }
        assert_eq!(self.focused(), id, "the focus keys reach the terminal");
    }

    fn screen(&self, id: TerminalId) -> String {
        self.window
            .read_with(&self.cx, |this, cx| {
                let view = this.terminal(id).unwrap().read(cx);
                let term = view.pty().term().lock();
                term.renderable_content()
                    .display_iter
                    .map(|cell| cell.c)
                    .collect()
            })
            .unwrap()
    }

    fn wait_for_screen(&mut self, id: TerminalId, text: &str) {
        let start = Instant::now();
        while !self.screen(id).contains(text) {
            assert!(
                start.elapsed() < PATIENCE,
                "timed out waiting for {text:?} in {:?}",
                self.screen(id)
            );
            self.settle(20);
        }
    }

    fn write(&self, id: TerminalId, bytes: &[u8]) {
        self.window
            .read_with(&self.cx, |this, cx| {
                this.terminal(id)
                    .unwrap()
                    .read(cx)
                    .pty()
                    .write(bytes.to_vec());
            })
            .unwrap();
    }

    /// Types `command` and Enter into the shell of terminal `id`, and waits until its screen
    /// shows `until`.
    fn run(&mut self, id: TerminalId, command: &str, until: &str) {
        self.wait_for_screen(id, "$ ");
        self.write(id, format!("{command}\r").as_bytes());
        self.wait_for_screen(id, until);
        self.settle(150);
    }

    /// Waits until the preview has loaded its file, and gives the highlighting time to finish.
    fn wait_for_preview(&mut self) {
        self.wait("the preview loads", |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).preview().is_some())
        });
        self.settle(500);
    }

    /// Finds `query` with the file search and opens the first match in the preview.
    fn open_file(&mut self, query: &str) {
        self.keys("cmd-p");
        self.type_field(query);
        self.wait("the file search finds the file", |this, cx| {
            this.file_search()
                .is_some_and(|view| view.read(cx).search().matches().count() > 0)
        });
        self.keys("enter");
        self.wait_for_preview();
    }

    /// The middle of the title row of terminal `id`, in logical pixels.
    fn title_point(&self, id: TerminalId) -> Point<Pixels> {
        let rect = self.rect(id);
        let (x, y) = cell_point(f32::from(rect.x), f32::from(rect.y));
        let (right, _) = cell_point(f32::from(rect.x + rect.width), 0.);
        point(
            px(f32::midpoint(x, right)),
            px(y + GAP + TITLE_ROW_HEIGHT / 2.),
        )
    }

    /// The middle of terminal `id`, in logical pixels.
    fn middle(&self, id: TerminalId) -> Point<Pixels> {
        let rect = self.rect(id);
        let (x, y) = cell_point(
            f32::from(rect.x) + f32::from(rect.width) / 2.,
            f32::from(rect.y) + f32::from(rect.height) / 2.,
        );
        point(px(x), px(y))
    }
}

/// The direction of the focus key that moves from the terminal at `from` towards the one at
/// `to`. Terminals never overlap, so `to` lies wholly on one side of `from`.
fn direction(from: Rect, to: Rect) -> Direction {
    if to.y >= from.y + from.height {
        Direction::Down
    } else if to.y + to.height <= from.y {
        Direction::Up
    } else if to.x >= from.x + from.width {
        Direction::Right
    } else {
        Direction::Left
    }
}

/// The point in logical pixels of the corner of the grid's cell at `column` and `row`, in the
/// window with the sidebar. The grid lies right of the sidebar and under the toolbar, with a
/// gap at the right and the bottom.
fn cell_point(column: f32, row: f32) -> (f32, f32) {
    let width = DEFAULT_WINDOW_WIDTH - SIDEBAR_WIDTH - GAP;
    let height = DEFAULT_WINDOW_HEIGHT - TOOLBAR_HEIGHT - GAP;
    (
        SIDEBAR_WIDTH + width * column / f32::from(COLUMNS),
        TOOLBAR_HEIGHT + height * row / f32::from(ROWS),
    )
}

fn mouse_move(position: Point<Pixels>, button: Option<MouseButton>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: button,
        modifiers: Modifiers::default(),
    })
}

/// The scratch home that `site/shots.sh` sets, which must lie in the temp folder, because the
/// test writes the sample repo into it.
fn scratch_home() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").unwrap())
        .canonicalize()
        .unwrap();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    assert!(
        home.starts_with(&temp),
        "HOME is {}, and site/shots.sh sets it to a folder in {}",
        home.display(),
        temp.display()
    );
    home
}

/// Writes the shell's and git's config into `home`, and the sample project's command `lantern`
/// into `~/.local/bin`, which Ruta puts on its shells' PATH.
fn write_home(home: &Path) {
    testing::write(
        home,
        ".zshrc",
        "PROMPT='%F{blue}%1~%f %F{green}$%f '\n\
         export CLICOLOR=1 LSCOLORS=ExGxFxdxCxDxDxhbadExEx\n\
         unsetopt PROMPT_SP\n",
    );
    testing::write(
        home,
        ".gitconfig",
        "[user]\n\tname = Sam Rivera\n\temail = sam@example.com\n\
         [commit]\n\tgpgsign = false\n[init]\n\tdefaultBranch = main\n\
         [core]\n\tpager = cat\n[advice]\n\tstatusHints = false\n",
    );
    testing::write_with_mode(home, ".local/bin/lantern", LANTERN, 0o755);
}

/// The sample project's own command. It prints what a small web server and its test run
/// would print, with pauses, so a terminal shows a running command for a while.
const LANTERN: &str = r#"#!/bin/sh
dim='\033[2m' green='\033[32m' yellow='\033[33m' red='\033[31m' bold='\033[1m' off='\033[0m'
case $1 in
serve)
    printf '\033]2;lantern serve\007'
    printf "Serving ${bold}site/${off} on http://127.0.0.1:8080\n"
    printf "Live reload is on, watching 3 files\n\n"
    printf "${dim}09:41:02${off}  GET  /              ${green}200${off}  1.2 ms\n"
    printf "${dim}09:41:02${off}  GET  /style.css     ${green}200${off}  0.4 ms\n"
    printf "${dim}09:41:03${off}  GET  /favicon.ico   ${red}404${off}  0.1 ms\n"
    printf "${dim}09:41:03${off}  GET  /reload        ${green}200${off}  stream\n"
    printf "${dim}09:42:17${off}  ${yellow}changed${off}  site/style.css\n"
    printf "${dim}09:42:17${off}  GET  /style.css     ${green}200${off}  0.3 ms\n"
    printf "${dim}09:43:40${off}  GET  /health        ${green}200${off}  0.1 ms\n"
    while :; do sleep 3600; done
    ;;
test)
    printf "Running 6 tests\n"
    for name in routes::health routes::index routes::missing_file \
        reload::one_event_per_change config::default_port config::reads_root; do
        printf "  ${green}pass${off}  %s\n" "$name"
    done
    printf "\n${green}6 passed${off} in 0.04 s\n"
    ;;
build)
    printf "Building ${bold}lantern${off} 0.4.0\n"
    printf "  site/index.html   1.2 KB\n"
    printf "  site/style.css    0.4 KB\n"
    sleep 1.5
    printf "${green}Built${off} in 1.6 s\n"
    ;;
esac
"#;

/// A sample repo at `~/code/lantern` with five commits and no changes. Returns the repo.
fn sample_repo(home: &Path) -> PathBuf {
    let repo = home.join("code/lantern");
    std::fs::create_dir_all(&repo).unwrap();
    let commits: [(&str, &[(&str, &str)]); 5] = [
        (
            "Serve a folder of static files",
            &[
                ("Cargo.toml", CARGO_TOML),
                (".gitignore", "/target\n"),
                ("src/main.rs", MAIN),
                ("src/server.rs", SERVER),
                ("site/index.html", INDEX),
                ("site/style.css", STYLE),
            ],
        ),
        (
            "Add the routes module",
            &[("src/routes.rs", ROUTES), ("tests/routes.rs", ROUTES_TEST)],
        ),
        (
            "Reload the browser when a file changes",
            &[("src/reload.rs", RELOAD)],
        ),
        (
            "Read the port from lantern.toml",
            &[("src/config.rs", CONFIG), ("lantern.toml", LANTERN_TOML)],
        ),
        (
            "Write the README",
            &[("README.md", README), ("CHANGELOG.md", CHANGELOG)],
        ),
    ];
    git(&repo, &["init", "-q"]);
    // A day apart, so `git log` shows a history and not one minute.
    for (day, (message, files)) in (24..).zip(commits) {
        for (path, text) in files {
            testing::write(&repo, path, text);
        }
        git(&repo, &["add", "-A"]);
        let date = format!("2026-11-{day}T10:{day}:00");
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["commit", "-q", "-m", message])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .status()
            .unwrap();
        assert!(status.success(), "git commit {message:?}");
    }
    repo
}

/// Gives the sample repo a staged change, two changed files and a new file, so the changes
/// list and the diff have content.
fn change_repo(repo: &Path) {
    testing::write(repo, "Cargo.toml", &CARGO_TOML.replace("0.3.0", "0.4.0"));
    git(repo, &["add", "Cargo.toml"]);
    testing::write(repo, "src/routes.rs", ROUTES_WITH_VERSION);
    testing::write(repo, "src/version.rs", VERSION);
    testing::write(repo, "README.md", &README.replace(README_ROADMAP, ""));
}

/// Runs git in `root` with the config of the scratch home.
fn git(root: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

const CARGO_TOML: &str = "[package]
name = \"lantern\"
version = \"0.3.0\"
edition = \"2024\"

[dependencies]
hyper = \"1\"
notify = \"9\"
tokio = { version = \"1\", features = [\"full\"] }
";

const MAIN: &str = "mod config;
mod reload;
mod routes;
mod server;

#[tokio::main]
async fn main() {
    let config = config::read(\"lantern.toml\");
    server::serve(config).await;
}
";

const SERVER: &str = "use crate::config::Config;

/// Serves the site folder until the process ends.
pub async fn serve(config: Config) {
    let addr = ([127, 0, 0, 1], config.port).into();
    println!(\"Serving {} on http://{addr}\", config.root.display());
    crate::routes::listen(addr, config.root).await;
}
";

const INDEX: &str = "<!doctype html>
<title>Lantern</title>
<link rel=\"stylesheet\" href=\"style.css\">
<h1>It works</h1>
";

const STYLE: &str = "body {
  font: 16px system-ui;
  margin: 4rem;
}
";

const ROUTES: &str = "use std::path::Path;

/// The answer of the health route.
pub fn health() -> &'static str {
    \"ok\"
}

/// Answers a request for `path` from the files in `root`.
pub fn answer(root: &Path, path: &str) -> Vec<u8> {
    match path {
        \"/health\" => health().into(),
        \"/reload\" => crate::reload::stream(),
        _ => std::fs::read(root.join(&path[1..])).unwrap_or_default(),
    }
}
";

const ROUTES_WITH_VERSION: &str = "use std::path::Path;

use crate::version;

/// The answer of the health route.
pub fn health() -> &'static str {
    \"ok\"
}

/// Answers a request for `path` from the files in `root`.
pub fn answer(root: &Path, path: &str) -> Vec<u8> {
    match path {
        \"/health\" => health().into(),
        \"/version\" => version::current().into(),
        \"/reload\" => crate::reload::stream(),
        _ => match std::fs::read(root.join(&path[1..])) {
            Ok(bytes) => bytes,
            Err(_) => not_found(path),
        },
    }
}

/// The page for a path that names no file.
fn not_found(path: &str) -> Vec<u8> {
    format!(\"<h1>Not found</h1><p>{path}</p>\").into_bytes()
}
";

const VERSION: &str = "/// The version of the running server, from `Cargo.toml`.
pub fn current() -> &'static str {
    env!(\"CARGO_PKG_VERSION\")
}
";

const ROUTES_TEST: &str = "#[test]
fn health_returns_ok() {
    assert_eq!(lantern::routes::health(), \"ok\");
}
";

const RELOAD: &str = "use notify::{RecursiveMode, Watcher};

/// Sends an event to every open page when a file in `root` changes.
pub fn watch(root: &std::path::Path) -> notify::Result<()> {
    let mut watcher = notify::recommended_watcher(|_| broadcast())?;
    watcher.watch(root, RecursiveMode::Recursive)
}

fn broadcast() {}
";

const CONFIG: &str = "use std::path::PathBuf;

pub struct Config {
    pub root: PathBuf,
    pub port: u16,
}

pub fn read(path: &str) -> Config {
    let _ = path;
    Config { root: \"site\".into(), port: 8080 }
}
";

const LANTERN_TOML: &str = "root = \"site\"\nport = 8080\n";

const CHANGELOG: &str = "# Changelog

## 0.3.0

- Read the port from `lantern.toml`
- Reload the browser when a file changes
";

const README: &str = "---
title: Lantern
status: beta
---

# Lantern

A small HTTP server for a folder of static files, with live reload.

## Features

- Serves any folder with `lantern serve`
- Reloads the browser when a file changes
- Answers `/health` for load balancers

## Quick start

```sh
cargo install --path .
lantern serve --port 8080
```

## Routes

| Path | Returns |
| --- | --- |
| `/` | `index.html` |
| `/health` | `ok` |
| `/reload` | an event stream |

## Roadmap

- [x] Static files
- [x] Live reload
- [ ] Compression

See [the changelog](CHANGELOG.md) for what changed.
";

/// The part of the README that the uncommitted change removes, so the diff of the README
/// has a removed line too.
const README_ROADMAP: &str = "- [ ] Compression\n";

/// Opens the window with zsh in `repo`, at the size of a new window and with the sidebar.
fn open_window(repo: &Path) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let mut cx = HeadlessAppContext::with_platform(
        crate::test_text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.allow_parking();
    cx.update(|cx| {
        settings::apply(Ok(Config::defaults(Platform::current())), cx);
        connect_to_test_shell_host(cx);
    });
    // `-d` leaves out the system's startup files, such as macOS's `/etc/zshrc_Apple_Terminal`,
    // so the shell reads only the scratch home's `.zshrc`.
    let shell = Shell {
        program: "/bin/zsh".into(),
        args: vec!["-d".into(), "-i".into()],
    };
    let window = cx
        .open_window(
            size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
            |window, cx| cx.new(|cx| RutaWindow::new(shell, repo, window, cx)),
        )
        .unwrap();
    // GPUI runs focus listeners only in the active window, and the bell gives the attention
    // mark only there.
    cx.update_window(window.into(), |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    (cx, window)
}

#[test]
#[ignore = "makes the stills of the README and the site, and site/shots.sh runs it"]
fn stills() {
    let out = PathBuf::from(std::env::var("RUTA_SHOTS").expect("RUTA_SHOTS names the folder"));
    std::fs::create_dir_all(&out).unwrap();
    let home = scratch_home();
    write_home(&home);
    let repo = sample_repo(&home);
    change_repo(&repo);
    let (cx, window) = open_window(&repo);
    let mut shots = Shots {
        cx,
        window,
        out,
        pointer: String::new(),
    };

    // The grid with four terminals: two on the left and two on the right.
    shots.wait("the sidebar lists the repo", |this, cx| {
        this.sidebar(cx).location().is_some() && this.sidebar(cx).changed_files() == 4
    });
    let log = shots.focused();
    shots.keys("cmd-d");
    let server = shots.focused();
    shots.keys("cmd-shift-d");
    let status = shots.focused();
    shots.focus(log);
    shots.keys("cmd-shift-d");
    let tests = shots.focused();
    shots.run(
        log,
        "git log --oneline --graph --decorate",
        "Serve a folder",
    );
    shots.run(server, "lantern serve", "/health");
    shots.run(status, "git status --short", "version.rs");
    shots.run(tests, "lantern test", "6 passed");
    shots.focus(log);
    shots.wait("the server runs", |this, _| {
        this.status(server).unwrap().mark() == Mark::Running
    });
    shots.shoot("grid");

    // A build in a terminal without the focus rings the bell when it is done.
    shots.focus(status);
    shots.write(status, b"lantern build && printf '\\a'\r");
    shots.wait_for_screen(status, "Building");
    shots.focus(log);
    shots.wait("the bell gives the attention mark", |this, _| {
        this.status(status).unwrap().mark() == Mark::Attention
    });
    shots.shoot("attention-mark");
    shots.focus(status);
    shots.focus(log);

    shots.keys("cmd-shift-g");
    let routes = repo.join("src/routes.rs");
    for _ in 0..4 {
        let selected = shots
            .window
            .read_with(&shots.cx, |this, cx| this.sidebar(cx).selected_path())
            .unwrap();
        if selected.as_ref() == Some(&routes) {
            break;
        }
        shots.keys("down");
    }
    shots.shoot("changes-list");

    shots.keys("enter");
    shots.wait_for_preview();
    shots.shoot("preview-diff");
    // The file tree is the sidebar's view in the stills that follow.
    shots.keys("escape cmd-shift-e escape");

    shots.keys("cmd-p");
    shots.type_field("rout");
    shots.wait("the file search finds both routes files", |this, cx| {
        this.file_search()
            .is_some_and(|view| view.read(cx).search().matches().count() == 2)
    });
    shots.shoot("file-search");
    shots.keys("enter");
    shots.wait_for_preview();
    shots.shoot("preview-file");
    shots.keys("escape");

    shots.open_file("readme");
    shots.wait("the Markdown renders", |this, cx| {
        this.preview()
            .and_then(|view| view.read(cx).rendered_text(cx))
            .is_some_and(|text| !text.is_empty())
    });
    shots.shoot("rendered-markdown");
    shots.keys("escape");

    shots.keys("cmd-shift-p");
    shots.wait("the palette opens", |this, _| this.palette().is_some());
    shots.shoot("command-palette");
    shots.keys("escape");

    shots.keys("cmd-shift-enter");
    shots.run(log, "git log --stat", "Serve a folder");
    shots.shoot("zoomed-terminal");
    shots.keys("cmd-shift-enter");

    // A title dragged onto another terminal, which would swap the two, on an arrangement of
    // uneven sizes.
    shots.keys("cmd-ctrl-right cmd-ctrl-right cmd-ctrl-down");
    let from = shots.title_point(tests);
    let to = shots.middle(server);
    shots.mouse(mouse_move(from, None));
    shots.mouse(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    }));
    let halfway = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    shots.mouse(mouse_move(halfway, Some(MouseButton::Left)));
    shots.mouse(mouse_move(to, Some(MouseButton::Left)));
    let target = shots
        .window
        .read_with(&shots.cx, |this, _| {
            this.drag.and_then(|drag| drag.swap_target())
        })
        .unwrap();
    assert_eq!(
        target,
        Some(server),
        "the dragged title would swap with the server"
    );
    writeln!(
        shots.pointer,
        "swap\t{}\t{}",
        f32::from(to.x),
        f32::from(to.y)
    )
    .unwrap();
    shots.shoot("swap");
    // A title dropped on its own terminal changes nothing.
    shots.mouse(mouse_move(from, Some(MouseButton::Left)));
    shots.mouse(PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position: from,
        modifiers: Modifiers::default(),
        click_count: 1,
    }));

    shots.focus(server);
    shots.keys("cmd-m");
    shots.focus(tests);
    shots.keys("cmd-m");
    shots.focus(log);
    shots.shoot("minimized-bar");

    let group = shots
        .window
        .read_with(&shots.cx, |this, cx| {
            this.terminal(server)
                .unwrap()
                .read(cx)
                .pty()
                .probe()
                .foreground
                .unwrap()
                .pid as i32
        })
        .unwrap();
    crate::process::terminate_group(group);
    shots.wait("the ended mark", |this, _| {
        matches!(this.status(server).unwrap().mark(), Mark::Ended(_))
    });
    shots.shoot("ended-mark");

    std::fs::write(shots.out.join("pointer.tsv"), &shots.pointer).unwrap();
}
