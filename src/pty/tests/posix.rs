//! These tests start real POSIX shells on real PTYs in a shell host that runs in a thread,
//! and put `~/.local/bin` on a POSIX PATH.

use super::*;
use alacritty_terminal::event::Event;
use alacritty_terminal::term::TermMode;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::process;
use crate::pty::hosted::with_local_bin;

use crate::shell_host::tests::shared_connection;
use crate::shell_integration::ExitStatus;
use crate::testing::{self, sh, wait_for};

/// Waits until `pty` shows the prompt of `/bin/sh`. A line typed before it is echoed before it,
/// and the prompt then starts the line that the command prints on.
fn wait_for_prompt(pty: &Pty) {
    testing::wait_for_showing(
        "the shell shows its prompt",
        || screen_text(pty).contains('$'),
        || format!("the screen shows:\n{}", screen_text(pty)),
    );
}

/// Starts `/bin/sh` in `folder` on a PTY of `size` in the shell host that the tests share, and
/// waits for its prompt.
fn spawn(folder: &Path, size: Size) -> anyhow::Result<(Pty, UnboundedReceiver<FeedEvent>)> {
    spawn_with_env(folder, size, &BTreeMap::new())
}

/// Starts `/bin/sh` as `spawn` does, with the variables of `env` as the `[env]` table.
fn spawn_with_env(
    folder: &Path,
    size: Size,
    env: &BTreeMap<String, String>,
) -> anyhow::Result<(Pty, UnboundedReceiver<FeedEvent>)> {
    let start = ShellStart {
        env: env.clone(),
        ..testing::shell_start(sh(), folder, size)
    };
    let (pty, events) = Pty::spawn(&shared_connection(), start)?;
    wait_for_prompt(&pty);
    Ok((pty, events))
}

#[test]
fn the_shell_starts_in_the_given_folder() {
    let folder = testing::folder("folder");
    let (pty, _events) = spawn(&folder, SIZE).unwrap();
    pty.write(b"pwd\r".to_vec());
    let expected = folder.to_string_lossy().into_owned();
    testing::wait_for_showing(
        "pwd prints the folder",
        || {
            screen_text(&pty)
                .lines()
                .any(|line| line.trim_end() == expected)
        },
        || format!("the screen shows:\n{}", screen_text(&pty)),
    );
}

#[test]
fn the_shell_gets_true_color_and_256_color_variables() {
    let (pty, _events) = spawn(&testing::folder("env"), SIZE).unwrap();
    pty.write(b"echo \"<$TERM $COLORTERM>\"\r".to_vec());
    wait_for("echo prints the variables", || {
        screen_text(&pty).contains("<xterm-256color truecolor>")
    });
}

#[test]
fn the_env_table_wins_over_the_variables_that_ruta_sets() {
    let env = BTreeMap::from([
        ("TERM".to_string(), "xterm".to_string()),
        ("RUTA_TEST".to_string(), "yes".to_string()),
    ]);
    let (pty, _events) = spawn_with_env(&testing::folder("env-table"), SIZE, &env).unwrap();
    pty.write(b"echo \"<$TERM $COLORTERM $RUTA_TEST>\"\r".to_vec());
    wait_for("echo prints the variables", || {
        screen_text(&pty).contains("<xterm truecolor yes>")
    });
}

/// Whether the shell of `pty` leads the process group in the foreground of its terminal.
fn shell_leads_the_foreground_group(pty: &Pty) -> bool {
    process::foreground_group(pty.pid()) == Some(pty.pid() as i32)
}

/// The name of the command in the foreground of `pty`, as the process probe finds it.
fn foreground_command(pty: &Pty) -> Option<String> {
    pty.probe().foreground.map(|foreground| foreground.name)
}

#[test]
fn the_child_pid_is_the_shell_and_leads_the_foreground_group_while_idle() {
    let (pty, _events) = spawn(&testing::folder("pid"), SIZE).unwrap();
    pty.write(b"echo \"<$$>\"\r".to_vec());
    let expected = format!("<{}>", pty.pid());
    wait_for("the shell prints its pid", || {
        screen_text(&pty).contains(&expected)
    });
    assert!(shell_leads_the_foreground_group(&pty));
    assert!(!pty.probe().is_running());
}

#[test]
fn a_command_in_the_foreground_counts_as_running() {
    let (pty, _events) = spawn(&testing::folder("running"), SIZE).unwrap();
    wait_for("the shell is idle", || {
        shell_leads_the_foreground_group(&pty)
    });
    pty.write(b"sleep 5\r".to_vec());
    wait_for("sleep runs", || pty.probe().is_running());
    // The shell hands the terminal to the new group before the copy of itself in that group
    // becomes `sleep`, and a Ctrl+C in between reaches only the copy.
    wait_for("the shell's copy becomes sleep", || {
        foreground_command(&pty).as_deref() == Some("sleep")
    });
    pty.write(vec![0x03]);
    wait_for("Ctrl+C stops sleep", || !pty.probe().is_running());
}

#[test]
fn the_exit_event_arrives_when_the_shell_exits() {
    let (pty, mut events) = spawn(&testing::folder("exit"), SIZE).unwrap();
    pty.write(b"exit\r".to_vec());
    wait_for("the exit event", || {
        std::iter::from_fn(|| events.try_recv().ok())
            .any(|event| matches!(event, FeedEvent::Terminal(Event::Exit)))
    });
}

#[test]
fn a_test_shell_keeps_its_history_in_the_folder_of_the_run_and_not_in_the_home_folder() {
    let folder = testing::folder("history");
    let home = folder.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = BTreeMap::from([("HOME".to_string(), home.display().to_string())]);
    // Wide enough for the path of the history file on one line.
    let wide = Size {
        columns: 300,
        ..SIZE
    };
    let (pty, mut events) = spawn_with_env(&folder, wide, &env).unwrap();
    pty.write(b"printf '<%s>\\n' \"$HISTFILE\"\r".to_vec());
    let printed = || {
        screen_text(&pty).lines().find_map(|line| {
            let path = line.trim_end().strip_prefix('<')?.strip_suffix('>')?;
            Some(path.to_string())
        })
    };
    testing::wait_for_showing(
        "the shell prints its history file",
        || printed().is_some(),
        || format!("the screen shows:\n{}", screen_text(&pty)),
    );
    let history = PathBuf::from(printed().unwrap());
    // The folder of a test has its resolved path, and the temp folder of macOS is a link.
    let history_folder = history
        .parent()
        .and_then(|parent| parent.canonicalize().ok());
    assert_eq!(
        history_folder.as_deref(),
        folder.parent(),
        "the history file is {}",
        history.display()
    );
    pty.write(b"exit\r".to_vec());
    wait_for("the exit event", || {
        std::iter::from_fn(|| events.try_recv().ok())
            .any(|event| matches!(event, FeedEvent::Terminal(Event::Exit)))
    });
    let written: Vec<_> = std::fs::read_dir(&home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(written, Vec::<std::ffi::OsString>::new());
}

/// Threads that start a child with pipes and read its output to the end, again and again,
/// until the value is dropped.
struct Readers(Arc<AtomicBool>);

impl Readers {
    fn start(count: usize) -> Readers {
        let stop = Arc::new(AtomicBool::new(false));
        for _ in 0..count {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::process::Command::new("/usr/bin/true")
                        .output()
                        .unwrap();
                }
            });
        }
        Readers(stop)
    }
}

impl Drop for Readers {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The file descriptors of the test program that stay open across an exec, by number. Each
/// shell that the program starts inherits them, unless the shell closes them. A step of a
/// GitHub Actions runner gets two such pipes, the ends of the runner's own channel between its
/// two processes, and passes them on to `cargo test`.
fn descriptors_kept_across_exec() -> BTreeSet<String> {
    std::fs::read_dir("/dev/fd")
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.parse().is_ok_and(kept_across_exec))
        .collect()
}

/// Whether `fd` is open and lacks close-on-exec.
fn kept_across_exec(fd: libc::c_int) -> bool {
    // SAFETY: F_GETFD only reads the flags of `fd`, and a closed `fd` gives -1.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    flags >= 0 && flags & libc::FD_CLOEXEC == 0
}

/// A line that has the shell print `held-<number>` for each of its file descriptors that is a
/// pipe, each on a line of its own, and then `checked-fds`, which the line that the terminal
/// echoes doesn't hold.
const PRINT_HELD_PIPES: &[u8] = b"for f in /dev/fd/*; do [ -p \"$f\" ] && printf 'held-%s\\n' \"${f#/dev/fd/}\"; done; printf '%s-%s\\n' checked fds\r";

#[test]
fn a_test_shell_holds_no_pipe_of_a_child_that_another_thread_starts() {
    // A pipe that the test program held before it started its shells is no pipe of another
    // thread's child.
    let inherited = descriptors_kept_across_exec();
    // std on macOS makes a child's pipe and marks it close-on-exec in two steps, and a shell
    // forked between the two keeps the pipe (`docs/facts.md`, macOS). A read of the child's
    // output then waits for the shell to end. Before the shells of `testing::sh` closed what
    // they inherit, a shell kept a pipe in four of six runs of this test.
    let _readers = Readers::start(8);
    // A shell host of its own, so its 200 starts don't hold up the other tests' shells.
    let connection = crate::shell_host::tests::connection();
    let start = || testing::shell_start(sh(), &testing::folder("pipes"), SIZE);
    for _ in 0..10 {
        let shells: Vec<Pty> = (0..20)
            .map(|_| Pty::spawn(&connection, start()).unwrap().0)
            .collect();
        for shell in &shells {
            wait_for_prompt(shell);
            shell.write(PRINT_HELD_PIPES.to_vec());
        }
        testing::wait_for("every shell checks its file descriptors", || {
            shells
                .iter()
                .all(|shell| screen_text(shell).contains("checked-fds"))
        });
        for shell in &shells {
            let screen = screen_text(shell);
            let held = screen
                .lines()
                .filter_map(|line| line.trim_end().strip_prefix("held-"))
                .any(|fd| !inherited.contains(fd));
            assert!(
                !held,
                "the shell holds a pipe, and the test program held {inherited:?}:\n{screen}"
            );
        }
    }
}

#[test]
fn a_resize_reaches_the_program() {
    let (mut pty, _events) = spawn(&testing::folder("resize"), SIZE).unwrap();
    // `spawn` waited for the prompt. Before readline shows it, it reads the PTY's size and
    // writes it back, and a resize in between is lost (`docs/facts.md`, Shells' startup).
    pty.resize(Size {
        columns: 100,
        lines: 30,
        ..SIZE
    });
    pty.write(b"stty size\r".to_vec());
    testing::wait_for_showing(
        "stty prints the new size",
        || {
            screen_text(&pty)
                .lines()
                .any(|line| line.trim_end() == "30 100")
        },
        || format!("the screen shows:\n{}", screen_text(&pty)),
    );
}

#[test]
fn the_folder_follows_cd() {
    let folder = testing::folder("cd");
    let inner = folder.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let (pty, _events) = spawn(&folder, SIZE).unwrap();
    assert_eq!(pty.folder(), Some(folder));
    pty.write(b"cd inner\r".to_vec());
    wait_for("the folder changes", || {
        pty.folder().as_ref() == Some(&inner)
    });
}

#[test]
fn the_login_shell_is_started_as_a_login_shell() {
    let shell = Shell::login();
    assert_ne!(shell.program, "");
    assert_eq!(shell.args, vec!["-l".to_string()]);
}

#[test]
fn the_foreground_command_is_named_while_it_runs() {
    let (pty, _events) = spawn(&testing::folder("command"), SIZE).unwrap();
    wait_for("the shell is idle", || {
        shell_leads_the_foreground_group(&pty)
    });
    assert_eq!(foreground_command(&pty), None);
    pty.write(b"sleep 5\r".to_vec());
    wait_for("sleep runs", || {
        foreground_command(&pty).as_deref() == Some("sleep")
    });
    pty.write(vec![0x03]);
    wait_for("Ctrl+C stops sleep", || foreground_command(&pty).is_none());
}

#[test]
fn the_foreground_command_is_named_after_its_group_leader_exits() {
    // In a pipeline the first process leads the group, and here it exits first.
    let (pty, _events) = spawn(&testing::folder("pipeline"), SIZE).unwrap();
    pty.write(b"true | sleep 5\r".to_vec());
    wait_for("the pipeline runs", || pty.probe().is_running());
    let group = process::foreground_group(pty.pid()).unwrap();
    wait_for("the group leader is gone", || !process::exists(group));
    // The member that runs `sleep` may still be a copy of the shell for a moment.
    wait_for("the command is named sleep", || {
        foreground_command(&pty).as_deref() == Some("sleep")
    });
    pty.write(vec![0x03]);
}
/// A home folder with `.local/bin` in it, and that folder.
fn home_with_local_bin(name: &str) -> (PathBuf, PathBuf) {
    let home = testing::folder(name);
    let local_bin = home.join(".local/bin");
    std::fs::create_dir_all(&local_bin).unwrap();
    (home, local_bin)
}

#[test]
fn local_bin_goes_in_front_of_the_path() {
    let (home, local_bin) = home_with_local_bin("local-bin-front");
    let expected = format!("{}:/usr/bin:/bin", local_bin.display());
    assert_eq!(
        with_local_bin(OsStr::new("/usr/bin:/bin"), &home),
        Some(expected.into())
    );
}

#[test]
fn a_path_with_local_bin_stays_as_it_is() {
    let (home, local_bin) = home_with_local_bin("local-bin-there");
    let path = format!("/usr/bin:{}/:/bin", local_bin.display());
    assert_eq!(with_local_bin(OsStr::new(&path), &home), None);
}

#[test]
fn a_home_without_local_bin_leaves_the_path_alone() {
    let home = testing::folder("local-bin-missing");
    assert_eq!(with_local_bin(OsStr::new("/usr/bin"), &home), None);
}

#[test]
fn an_empty_home_leaves_the_path_alone() {
    assert_eq!(with_local_bin(OsStr::new("/usr/bin"), Path::new("")), None);
}

#[test]
fn an_empty_path_becomes_local_bin() {
    let (home, local_bin) = home_with_local_bin("local-bin-empty-path");
    assert_eq!(
        with_local_bin(OsStr::new(""), &home),
        Some(local_bin.into_os_string())
    );
}

#[test]
fn a_program_can_turn_on_the_kitty_keyboard_protocol() {
    let (pty, _events) = spawn(&testing::folder("kitty"), SIZE).unwrap();
    // Claude Code pushes these flags: disambiguate the escape codes and report alternate keys.
    pty.write(b"printf '\\033[>5u'\r".to_vec());
    let flags = TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALTERNATE_KEYS;
    wait_for("the terminal takes the flags", || {
        pty.term().lock().mode().contains(flags)
    });
}

#[test]
fn a_command_in_the_foreground_gets_no_window_change_when_its_shell_is_shown_again() {
    let folder = testing::folder("winch");
    let connection = shared_connection();
    let (pty, _events) = spawn(&folder, SIZE).unwrap();
    pty.write(
        b"sh -c 'trap \"touch winched\" WINCH; touch trapped; while :; do sleep 0.1; done'\r"
            .to_vec(),
    );
    // The shell hands the terminal to the command's group before the command sets its trap,
    // and a SIGWINCH before the trap is lost.
    wait_for("the command sets its trap", || {
        folder.join("trapped").exists()
    });
    assert!(pty.probe().is_running());
    let listed = connection
        .list()
        .unwrap()
        .shells
        .into_iter()
        .find(|listed| listed.pid == pty.pid())
        .unwrap();

    // The state of the shell host's terminal is whole, so nothing asks the command to draw
    // again (ADR 0009).
    let (attached, _events) = Pty::attach(&connection, &listed, &folder).unwrap().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!folder.join("winched").exists());
    attached.write(vec![0x03]);
}

/// Types a command into `pty` that reports `folder` the way cmd's prompt does on Windows
/// (ADR 0005).
fn report_folder(pty: &Pty, folder: &str) {
    pty.write(format!("printf '\\033]9;9;\"%s\"\\033\\\\' '{folder}'\r").into_bytes());
}

#[test]
fn a_folder_that_the_shell_reports_reaches_its_terminal_and_the_text_around_it_the_screen() {
    let (pty, _events) = spawn(&testing::folder("report"), SIZE).unwrap();
    assert_eq!(pty.reported_folder(), None);
    pty.write(
        b"printf '<before>\\033]7;file://host/tmp/re%%20ported\\033\\\\<after>\\n'\r".to_vec(),
    );
    wait_for("the first report arrives", || {
        pty.reported_folder() == Some(PathBuf::from("/tmp/re ported"))
    });
    wait_for("the text around the report shows", || {
        screen_text(&pty)
            .lines()
            .any(|line| line.trim_end() == "<before><after>")
    });
    report_folder(&pty, "/reported/second");
    wait_for("the second report arrives", || {
        pty.reported_folder() == Some(PathBuf::from("/reported/second"))
    });
}

#[test]
fn a_shown_shell_has_the_folder_it_reported_last() {
    let folder = testing::folder("report-replay");
    let connection = shared_connection();
    let (pty, _events) = spawn(&folder, SIZE).unwrap();
    report_folder(&pty, "/reported/before");
    wait_for("the report arrives", || pty.reported_folder().is_some());
    // The state of the shell host's terminal holds no report, so the folder comes with it.
    pty.write(b"printf 'later output'; touch done\r".to_vec());
    pty.detach();
    wait_for("the shell writes", || folder.join("done").exists());
    let listed = connection
        .list()
        .unwrap()
        .shells
        .into_iter()
        .find(|listed| listed.pid == pty.pid())
        .unwrap();

    let (shown, _events) = Pty::attach(&connection, &listed, &folder).unwrap().unwrap();
    assert_eq!(
        shown.reported_folder(),
        Some(PathBuf::from("/reported/before"))
    );
}

#[test]
fn a_shell_whose_output_no_one_read_yet_ends_when_its_terminal_closes() {
    let (pty, _events) = spawn(&testing::folder("unread"), SIZE).unwrap();
    pty.write(b"yes\r".to_vec());
    wait_for("yes prints", || {
        screen_text(&pty).lines().any(|line| line.trim_end() == "y")
    });
    let pid = pty.pid() as i32;
    pty.hang_up();
    wait_for("the shell ends", || !process::exists(pid));
}

#[test]
fn a_shell_that_prints_without_pause_holds_up_no_other_shell() {
    let connection = crate::shell_host::tests::connection();
    let start = |name: &str| testing::shell_start(sh(), &testing::folder(name), SIZE);
    let (flood, _flood_events) = Pty::spawn(&connection, start("flood")).unwrap();
    wait_for_prompt(&flood);
    flood.write(b"yes\r".to_vec());
    wait_for("yes prints", || {
        screen_text(&flood)
            .lines()
            .any(|line| line.trim_end() == "y")
    });
    let (other, _other_events) = Pty::spawn(&connection, start("beside-flood")).unwrap();
    wait_for_prompt(&other);
    other.write(b"echo be$((1 + 1))side\r".to_vec());
    wait_for("the other shell answers", || {
        screen_text(&other)
            .lines()
            .any(|line| line.trim_end() == "be2side")
    });
    let pid = flood.pid() as i32;
    flood.hang_up();
    wait_for("the flood ends", || !process::exists(pid));
}

/// The bash on PATH when it is bash 4.4 or later, which prints `PS0` before each command line.
fn bash_with_ps0() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let bash = std::env::split_paths(&path)
        .map(|folder| folder.join("bash"))
        .find(|file| file.is_file())?;
    let version = std::process::Command::new(&bash)
        .args(["-c", "echo \"${BASH_VERSINFO[0]} ${BASH_VERSINFO[1]}\""])
        .output()
        .ok()?;
    let version = String::from_utf8_lossy(&version.stdout);
    let mut numbers = version.split_whitespace().map(str::parse::<u32>);
    let (Some(Ok(major)), Some(Ok(minor))) = (numbers.next(), numbers.next()) else {
        return None;
    };
    (major, minor).ge(&(4, 4)).then_some(bash)
}

// macOS's own bash is 3.2, so this test checks something on Linux and with a newer bash.
#[test]
fn bash_marks_the_start_and_the_end_of_a_command_line_that_is_only_a_subshell() {
    let Some(bash) = bash_with_ps0() else {
        eprintln!("PATH has no bash 4.4 or later, so this test checks nothing");
        return;
    };
    let folder = testing::folder("bash-subshell");
    // A scratch home, so that the startup files of the user who runs the tests don't run.
    let home = folder.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let start = ShellStart {
        env: BTreeMap::from([("HOME".to_string(), home.display().to_string())]),
        ..testing::shell_start(
            Shell {
                program: bash.display().to_string(),
                args: Vec::new(),
            },
            &folder,
            SIZE,
        )
    };
    let (pty, _events) = Pty::spawn(&shared_connection(), start).unwrap();
    wait_for("bash shows its prompt", || {
        pty.command_report().is_at_prompt()
    });
    pty.write(b"(exit 3)\r".to_vec());
    testing::wait_for_showing(
        "the end mark of the subshell",
        || pty.command_report().last_ended().is_some(),
        || format!("the screen shows:\n{}", screen_text(&pty)),
    );
    let ended = pty.command_report().last_ended().unwrap();
    assert_eq!(ended.exit_status, ExitStatus::Failed(3));
    assert!(
        ended.run_time.is_some(),
        "no start mark came before the end mark"
    );
}
