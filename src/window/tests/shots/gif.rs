//! Records the frames of the GIF of the README and the site, in dark mode. Four terminals
//! share the grid, and two of them run the user's real Claude Code on a small task each. The
//! first agent to finish rings the bell and gets the attention mark, the changes list shows
//! its edit, the diff opens in the preview, and a drag of a title swaps two terminals.
//!
//! Each frame is a PNG in `RUTA_SHOTS` named `gif-<number>-dark.png`, so `site/compose.swift`
//! frames it as it frames a still. `frames.tsv` lists the frames with how many ticks of the
//! GIF's 15 frames per second each shows, and `pointer.tsv` lists the pointer of the frames
//! that show one. `site/shots.sh --gif` runs the test and encodes the GIF.
//!
//! The agents count against the user's Claude plan. Their tasks are fixed and small, they run
//! at low effort, and they may only read and edit files, not run commands.

use image::RgbaImage;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};

use super::*;

/// How long the agents may take to start and finish. A run that takes longer stops, so a
/// stuck agent doesn't keep spending the user's plan.
const AGENT_PATIENCE: Duration = Duration::from_secs(240);

/// How often the time lapse of the working agents records a frame at first, in wall-clock
/// time. The time lapse keeps its frames in memory, because writing a PNG takes longer than
/// painting one, and it records half as often each time it has twice the frames it keeps.
const SAMPLE_EVERY: u64 = 100;

/// How many frames of the time lapse the GIF keeps at most, and how many ticks they show
/// together. The agents take a different time on each run, and the GIF's length stays the
/// same.
const TIME_LAPSE_FRAMES: usize = 36;
const TIME_LAPSE_TICKS: u32 = 90;

/// The two agents' tasks: the file each edits and its prompt. The first is the smaller, so it
/// usually finishes first.
const TASKS: [(&str, &str); 2] = [
    (
        "src/routes.rs",
        "Add a /version route to src/routes.rs. Edit only that file.",
    ),
    (
        "README.md",
        "Document lantern.toml in a short section of README.md. Edit only that file.",
    ),
];

/// The pointer that a frame shows, which the compose step draws, because the headless
/// renderer draws none.
#[derive(Clone, Copy)]
enum Pointer {
    Arrow,
    ClosedHand,
}

struct Film {
    shots: Shots,
    frames: usize,
    /// Lines of `frames.tsv`: a frame's name and its ticks.
    manifest: String,
    pointer: Option<(Point<Pixels>, Pointer)>,
}

impl Film {
    fn capture(&mut self) -> RgbaImage {
        repaint(&mut self.shots.cx, self.shots.window);
        screenshot(&mut self.shots.cx, self.shots.window)
    }

    /// Writes `image` as the next frame, which shows for `ticks`.
    fn save(&mut self, image: &RgbaImage, ticks: u32) {
        self.frames += 1;
        let name = format!("gif-{:05}", self.frames);
        let file = std::fs::File::create(self.shots.out.join(format!("{name}-dark.png"))).unwrap();
        let encoder = PngEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            CompressionType::Fast,
            FilterType::Adaptive,
        );
        image.write_with_encoder(encoder).unwrap();
        if let Some((at, pointer)) = self.pointer {
            let kind = match pointer {
                Pointer::Arrow => "arrow",
                Pointer::ClosedHand => "hand",
            };
            writeln!(
                self.shots.pointer,
                "{name}\t{}\t{}\t{kind}",
                f32::from(at.x),
                f32::from(at.y)
            )
            .unwrap();
        }
        writeln!(self.manifest, "{name}\t{ticks}").unwrap();
    }

    /// Paints the window and writes it as a frame that shows for `ticks`.
    fn hold(&mut self, ticks: u32) {
        let image = self.capture();
        self.save(&image, ticks);
    }

    /// Presses the keys, lets the window answer, and holds the frame for `ticks`.
    fn step(&mut self, keys: &str, ticks: u32) {
        self.shots.keys(keys);
        self.shots.settle(100);
        self.hold(ticks);
    }

    /// Moves the pointer to `to` in `frames` frames of one tick each, with the left button
    /// held while `drag` holds.
    fn glide(&mut self, from: Point<Pixels>, to: Point<Pixels>, frames: u16, drag: bool) {
        let kind = if drag {
            Pointer::ClosedHand
        } else {
            Pointer::Arrow
        };
        for frame in 1..=frames {
            // Eased, so the pointer slows down as it reaches its target, as a hand's does.
            let t = f32::from(frame) / f32::from(frames);
            let t = 1. - (1. - t) * (1. - t);
            let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            self.shots
                .mouse(mouse_move(at, drag.then_some(MouseButton::Left)));
            self.pointer = Some((at, kind));
            self.hold(1);
        }
    }

    /// Records a frame every `SAMPLE_EVERY` until one of the `agents` has the attention mark,
    /// and keeps `TIME_LAPSE_FRAMES` of them, spread evenly. Then it holds the frame with the
    /// attention mark for `hold` ticks. Returns the agent that finished.
    fn time_lapse(&mut self, agents: [TerminalId; 2], hold: u32) -> TerminalId {
        let start = Instant::now();
        let mut samples = Vec::new();
        let mut every = SAMPLE_EVERY;
        let finished = loop {
            let finished = agents.into_iter().find(|&id| {
                self.shots
                    .window
                    .read_with(&self.shots.cx, |this, _| {
                        this.status(id).unwrap().mark() == Mark::Attention
                    })
                    .unwrap()
            });
            if let Some(id) = finished {
                break id;
            }
            assert!(
                start.elapsed() < AGENT_PATIENCE,
                "no agent finished: {:?} {:?}",
                self.shots.screen(agents[0]),
                self.shots.screen(agents[1])
            );
            samples.push(self.capture());
            if samples.len() == 2 * TIME_LAPSE_FRAMES {
                samples = samples.into_iter().step_by(2).collect();
                every *= 2;
            }
            self.shots.settle(every);
        };
        // Captured before the samples are written, which takes seconds, so the other agent
        // shows where it was.
        let attention = self.capture();
        let kept = keep_evenly(samples.len(), TIME_LAPSE_FRAMES);
        let count = u32::try_from(kept.len()).unwrap();
        for (index, &sample) in (0..).zip(&kept) {
            // Spread the ticks over the frames, so they add up to the time lapse's length.
            let ticks = (index + 1) * TIME_LAPSE_TICKS / count - index * TIME_LAPSE_TICKS / count;
            self.save(&samples[sample], ticks);
        }
        self.save(&attention, hold);
        finished
    }
}

/// The indexes of `count` items out of `total`, spread evenly, with the first and the last.
fn keep_evenly(total: usize, count: usize) -> Vec<usize> {
    if total <= count {
        return (0..total).collect();
    }
    (0..count)
        .map(|index| index * (total - 1) / (count - 1))
        .collect()
}

/// The Stop hook of the agents: it rings the bell on the terminal of its first ancestor that
/// has one. `ps` names a terminal as `ttys001` or as `s001`.
const RING: &str = r#"#!/bin/sh
pid=$PPID
while [ "$pid" -gt 1 ]; do
    tty=$(ps -o tty= -p "$pid" | tr -d ' ')
    case $tty in
    '' | '?'*) pid=$(ps -o ppid= -p "$pid" | tr -d ' ') ;;
    tty*) printf '\a' >"/dev/$tty"; exit ;;
    *) printf '\a' >"/dev/tty$tty"; exit ;;
    esac
done
"#;

/// Puts a `claude` command in the scratch home's `~/.local/bin` that runs the user's Claude
/// Code, and gives it the login and a trusted sample repo.
fn write_claude(home: &Path, real_home: &Path, repo: &Path) {
    // Claude Code refuses to start inside another Claude Code session, which may run this
    // test, so the command leaves out that session's variables. The flags keep each agent to
    // reading and editing files, with no MCP servers.
    testing::write_with_mode(
        home,
        ".local/bin/claude",
        &format!(
            "#!/bin/sh\n\
             for v in $(env | grep -oE '^(CLAUDE[A-Z_]*|AI_AGENT)='); do unset \"${{v%=}}\"; done\n\
             exec '{}' --effort low --permission-mode acceptEdits --disallowedTools=Bash \
             --strict-mcp-config \"$@\"\n",
            real_home.join(".local/bin/claude").display()
        ),
        0o755,
    );
    // Claude Code rings no bell when it finishes, so a Stop hook rings it, which gives the
    // attention mark. Claude Code runs a hook without a controlling terminal, so the hook
    // rings the bell on the terminal of its first ancestor that has one.
    let ring = testing::write_with_mode(home, ".local/bin/ring", RING, 0o755);
    // The scratch home's own settings leave out the user's plugins, hooks and status line.
    let settings = serde_json::json!({
        "theme": "dark",
        "spinnerTipsEnabled": false,
        "hooks": {
            "Stop": [{ "hooks": [{ "type": "command", "command": ring.to_str().unwrap() }] }]
        }
    });
    testing::write(home, ".claude/settings.json", &settings.to_string());
    // `security` finds the login keychain, which holds the login, under `$HOME`.
    std::fs::create_dir_all(home.join("Library")).unwrap();
    std::os::unix::fs::symlink(
        real_home.join("Library/Keychains"),
        home.join("Library/Keychains"),
    )
    .unwrap();
    // A copy of the user's state with the sample repo trusted, because the trust question
    // defaults to "No". The user's own file stays as it is.
    let state = std::fs::read_to_string(real_home.join(".claude.json")).unwrap();
    let mut state: serde_json::Value = serde_json::from_str(&state).unwrap();
    state["projects"][repo.to_str().unwrap()] = serde_json::json!({
        "hasTrustDialogAccepted": true,
        "hasCompletedProjectOnboarding": true,
    });
    std::fs::write(home.join(".claude.json"), state.to_string()).unwrap();
}

#[test]
#[ignore = "records the GIF with the user's Claude Code, and site/shots.sh --gif runs it"]
fn gif() {
    let out = PathBuf::from(std::env::var("RUTA_SHOTS").expect("RUTA_SHOTS names the folder"));
    let real_home =
        PathBuf::from(std::env::var("RUTA_REAL_HOME").expect("RUTA_REAL_HOME names the home"));
    std::fs::create_dir_all(&out).unwrap();
    let home = scratch_home();
    write_home(&home);
    let repo = sample_repo(&home);
    write_claude(&home, &real_home, &repo);
    let (mut cx, window) = open_window(&repo);
    follow_appearance(&mut cx, window, appearance(true));
    let mut film = Film {
        shots: Shots {
            cx,
            window,
            out,
            pointer: String::new(),
        },
        frames: 0,
        manifest: String::new(),
        pointer: None,
    };
    let shots = &mut film.shots;

    // Two agents on the left, the server and a shell on the right, and the changes list in
    // the sidebar, which fills while the agents edit.
    shots.wait("the sidebar lists the repo", |this, cx| {
        this.sidebar(cx).location().is_some()
    });
    let first = shots.focused();
    shots.keys("cmd-d");
    let server = shots.focused();
    shots.keys("cmd-shift-d");
    let shell = shots.focused();
    shots.focus(first);
    shots.keys("cmd-shift-d");
    let second = shots.focused();
    shots.keys("cmd-shift-g escape");
    shots.run(server, "lantern serve", "/health");
    shots.run(shell, "git log --oneline", "Serve a folder");
    shots.focus(shell);
    let agents = [first, second];
    for (id, (_, prompt)) in agents.into_iter().zip(TASKS) {
        shots.wait_for_screen(id, "$ ");
        shots.write(id, format!("claude '{prompt}'").as_bytes());
        shots.wait_for_screen(id, "claude '");
    }
    shots.settle(300);
    film.hold(24);

    for id in agents {
        film.shots.write(id, b"\r");
    }
    let finished = film.time_lapse(agents, 24);

    // The focus moves to the agent that finished, which clears its mark.
    film.shots.focus(finished);
    film.shots.settle(200);
    film.hold(14);

    // The changes list, with the agent's file selected, and its diff in the preview.
    let edited = repo.join(TASKS[agents.iter().position(|&id| id == finished).unwrap()].0);
    film.step("cmd-shift-g", 10);
    for _ in 0..4 {
        let selected = film
            .shots
            .window
            .read_with(&film.shots.cx, |this, cx| this.sidebar(cx).selected_path())
            .unwrap();
        if selected.as_ref() == Some(&edited) {
            break;
        }
        film.step("down", 6);
    }
    film.hold(8);
    film.shots.keys("enter");
    film.shots.wait_for_preview();
    film.hold(60);
    film.step("escape", 6);
    film.step("escape", 8);

    // A drag of the server's title onto the agent that finished swaps the two.
    let start = film.shots.middle(shell);
    let from = film.shots.title_point(server);
    let to = film.shots.middle(finished);
    let target = film.shots.rect(finished);
    film.shots.mouse(mouse_move(start, None));
    film.glide(start, from, 8, false);
    film.shots.mouse(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    }));
    film.pointer = Some((from, Pointer::ClosedHand));
    film.hold(3);
    film.glide(from, to, 10, true);
    film.hold(10);
    film.shots.mouse(PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position: to,
        modifiers: Modifiers::default(),
        click_count: 1,
    }));
    film.pointer = Some((to, Pointer::Arrow));
    assert_eq!(
        film.shots.rect(server),
        target,
        "the server takes the agent's place"
    );
    film.shots.settle(100);
    film.hold(36);

    std::fs::write(film.shots.out.join("frames.tsv"), &film.manifest).unwrap();
    std::fs::write(film.shots.out.join("pointer.tsv"), &film.shots.pointer).unwrap();
    // Claude Code and the server would outlive the test otherwise.
    for id in agents {
        film.shots.write(id, b"\x03\x03");
    }
    film.shots.settle(500);
    let group = film
        .shots
        .window
        .read_with(&film.shots.cx, |this, cx| {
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
}
