//! What the tests of every area share: scratch folders, git repos, the shell they start, the
//! wait for something that a shell, git or a file watcher makes true, and a line typed into a
//! window at once. This module is compiled only for tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(unix)]
use alacritty_terminal::vte::ansi::Rgb;

use gpui::{Keystroke, VisualTestContext};

use crate::shell_host::ShellStart;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;
use crate::terminal_size::Size;

mod generated;

pub(crate) use generated::{Random, near_valid, reads};

/// How long a test waits for a shell, git or a file watcher. A full run of the suite starts
/// hundreds of shells at once, and a wait that reaches this has lost its event.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Checks `condition` every 20 milliseconds until it holds, and fails the test with `what`
/// after `TIMEOUT`.
pub(crate) fn wait_for(what: &str, condition: impl FnMut() -> bool) {
    wait_for_showing(what, condition, String::new);
}

/// Like `wait_for`, and a failure also prints what `seen` gives at the end, such as the
/// processes or the screen that the test waited on.
pub(crate) fn wait_for_showing(
    what: &str,
    condition: impl FnMut() -> bool,
    seen: impl Fn() -> String,
) {
    wait_up_to(TIMEOUT, what, condition, seen);
}

/// Like `wait_for_showing`, with a timeout of the caller's own.
pub(crate) fn wait_up_to(
    timeout: Duration,
    what: &str,
    mut condition: impl FnMut() -> bool,
    seen: impl Fn() -> String,
) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < timeout, "timed out: {what}\n{}", seen());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The shell of the tests: `/bin/sh` without `-l`, so it reads no login files. On macOS it
/// first closes what it inherited, as `without_inherited` says, and then becomes `/bin/sh`
/// with no arguments.
#[cfg(unix)]
pub(crate) fn sh() -> Shell {
    let args = if cfg!(target_os = "macos") {
        vec!["-c".into(), without_inherited("exec /bin/sh")]
    } else {
        vec![]
    };
    Shell {
        program: "/bin/sh".into(),
        args,
    }
}

/// `line` of `/bin/sh`, run after the shell closes every file descriptor above 2 on macOS.
///
/// std on macOS makes a child's pipe and marks it close-on-exec in two steps (`docs/facts.md`,
/// macOS). The shell hosts of the tests run in threads of the test program, so a shell that
/// one forks between the two steps of another thread keeps the pipe, and a read of that
/// child's output, such as git's, waits until the shell ends. The app runs git and the shells
/// in two processes, and Linux makes the pipe in one step. The loop and `line` share one line,
/// so bash has parsed `line` before the loop closes the file of a script. dash, the `/bin/sh`
/// of Debian, takes only one digit in a redirection, so Linux keeps `line` as it is.
#[cfg(unix)]
pub(crate) fn without_inherited(line: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "for fd in /dev/fd/*; do fd=${{fd#/dev/fd/}}; \
             if [ \"$fd\" -gt 2 ]; then eval \"exec $fd>&-\" 2>/dev/null; fi; done; {line}"
        )
    } else {
        line.to_string()
    }
}

/// A shell that a test starts: a program with the shell's name in a scratch folder, which
/// runs the shell of that name on PATH with `HOME` and fish's XDG folders in a scratch home
/// folder that holds `files`. Returns `None` when PATH has no such shell, or when it is
/// macOS's own bash.
#[cfg(unix)]
pub(crate) fn shell_in_scratch_home(
    name: &str,
    args: &[&str],
    files: &[(&str, &str)],
) -> Option<Shell> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(real) = std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
    else {
        eprintln!("{name} isn't on PATH, so this test checks nothing");
        return None;
    };
    if cfg!(target_os = "macos") && real == Path::new("/bin/bash") {
        eprintln!("macOS's own bash gets no shell integration, so this test checks nothing");
        return None;
    }
    let home = folder(&format!("{name}-home"));
    for (file, text) in files {
        write(&home, file, text);
    }
    let home = home.display();
    let wrapper = write_with_mode(
        &folder(&format!("{name}-program")),
        name,
        &format!(
            "#!/bin/sh\n{}\n",
            without_inherited(&format!(
                "HOME='{home}' XDG_CONFIG_HOME='{home}/.config' \
                 XDG_DATA_HOME='{home}/.local/share' exec '{}' \"$@\"",
                real.display()
            ))
        ),
        0o755,
    );
    // On Linux a shell that another test thread forks while the file is open for writing
    // keeps it open until its exec, and the program can't start until then.
    wait_for("the shell's program can run", || {
        std::process::Command::new(&wrapper)
            .args(["-c", "true"])
            .output()
            .is_ok()
    });
    Some(Shell {
        program: wrapper.display().to_string(),
        args: args.iter().map(|&arg| arg.into()).collect(),
    })
}

/// A line that makes `/bin/sh` read lines without editing, echo or a prompt, and print the
/// `A` mark that a shell with integration prints at its prompt. After it, a line that a test
/// writes to the shell starts a command without a byte of output.
#[cfg(unix)]
pub(crate) const QUIET_PROMPT: &[u8] =
    b"{ set +o emacs; set +o vi; } 2>/dev/null; stty -echo; PS1=''; printf '\\033]133;A\\007'\r";

/// The shell of the tests on Windows: `cmd.exe` without the commands that the registry runs at
/// its start, so nothing but the test starts a child.
#[cfg(windows)]
pub(crate) fn sh() -> Shell {
    Shell {
        program: "cmd.exe".into(),
        args: vec!["/d".into()],
    }
}

/// The start of `shell` in `folder` on a PTY of `size`, as the config file's defaults give it:
/// no `[env]` table, the default lines of scrollback and shell integration, and no restored
/// text.
pub(crate) fn shell_start(shell: Shell, folder: &Path, size: Size) -> ShellStart {
    ShellStart {
        shell,
        env: BTreeMap::new(),
        folder: folder.to_path_buf(),
        size,
        scrollback: crate::config::SCROLLBACK_LINES,
        restored_text: Vec::new(),
        shell_integration: ShellIntegration::On,
    }
}

/// The relative `path` with `/` between its parts, as the tests write paths. A walk of a
/// folder on Windows joins the parts with `\`.
pub(crate) fn slashed(path: &Path) -> String {
    path.iter()
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// An empty folder under the folder of the run, with its resolved path. Each call gets a new
/// one, which is deleted when the thread that made it ends. The test harness runs each test on
/// a thread of its own and waits for that thread to end, so the folder goes when the test
/// ends, also when the test fails.
pub(crate) fn folder(name: &str) -> PathBuf {
    let folder = new_folder(name);
    TEST_FOLDERS.with(|folders| folders.0.borrow_mut().push(folder.clone()));
    folder
}

/// An empty folder like `folder` that outlives the test that makes it, for what the tests of
/// a run share, such as one shell host. It goes with the folder of the run.
pub(crate) fn shared_folder(name: &str) -> PathBuf {
    new_folder(name)
}

thread_local! {
    /// The folders that `folder` made on this thread.
    static TEST_FOLDERS: TestFolders = const { TestFolders(std::cell::RefCell::new(Vec::new())) };
}

/// The folders of one test, which are deleted when its thread ends.
struct TestFolders(std::cell::RefCell<Vec<PathBuf>>);

impl Drop for TestFolders {
    fn drop(&mut self) {
        for folder in self.0.get_mut().drain(..) {
            // A shell of the test may still write into the folder. What stays is deleted with
            // the folder of the run.
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// A new empty folder in the folder of the run, with its resolved path.
fn new_folder(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = run_folder().join(format!("{name}-{n}"));
    // A run of an earlier process with the same id may have left the folder.
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    without_verbatim_prefix(folder.canonicalize().unwrap())
}

/// The history file of every shell that the tests start, in the folder of the run. A shell
/// writes its history when it ends, and without this bash writes the tests' commands to the
/// user's `~/.bash_history`.
pub(crate) fn history_file() -> String {
    run_folder().join("shell-history").display().to_string()
}

/// The folder of this run of the tests in the temp folder.
static RUN_FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The folder of this run of the tests, which holds every folder that a test makes, so that
/// one deletion at the end of the run removes what the tests left. The process id in its name
/// keeps the runs of two checkouts apart. The name is short, because a socket's path has room
/// for 103 bytes on macOS, and a test's socket lies three folders deep in a folder of a test.
fn run_folder() -> &'static Path {
    RUN_FOLDER.get_or_init(|| {
        delete_run_folder_at_exit();
        std::env::temp_dir().join(format!("ruta-{}", std::process::id()))
    })
}

/// Has the process delete the folder of the run when it exits, after the last test. The test
/// harness exits through `exit` of the C library, also when a test failed.
#[cfg(unix)]
fn delete_run_folder_at_exit() {
    extern "C" fn delete() {
        if let Some(folder) = RUN_FOLDER.get() {
            // Nothing is left to report to at exit, and the system empties the temp folder.
            let _ = std::fs::remove_dir_all(folder);
        }
    }
    // The C library refuses only when its list of functions is full. The folder then stays,
    // as it does after a run that crashed.
    // SAFETY: `atexit` only stores the address of `delete`, a function that takes no argument,
    // returns nothing and doesn't unwind, as the C library calls it.
    let _ = unsafe { libc::atexit(delete) };
}

/// The tests run on Windows only in CI, whose machine is thrown away after the run, so the
/// folder of the run stays there.
#[cfg(windows)]
fn delete_run_folder_at_exit() {}

/// Puts a program named `claude` into `folder` that writes its arguments into the file
/// `arguments` beside it, and returns that file. A shell whose PATH starts with `folder`
/// runs it in place of Claude Code: a batch file on Windows, which PowerShell finds by its
/// `.cmd`, and a script of `/bin/sh` elsewhere.
pub(crate) fn install_claude_that_records_its_arguments(folder: &Path) -> PathBuf {
    let arguments = folder.join("arguments");
    #[cfg(windows)]
    write(
        folder,
        "claude.cmd",
        &format!("@>\"{}\" echo %*\r\n", arguments.display()),
    );
    #[cfg(unix)]
    {
        let program = write_with_mode(
            folder,
            "claude",
            &format!("#!/bin/sh\necho \"$@\" > '{}'\n", arguments.display()),
            0o755,
        );
        // On Linux a shell that another test thread forks while the file is open for writing
        // keeps it open until its exec, and the program can't start until then.
        wait_for("the program can run", || {
            Command::new(&program).output().is_ok()
        });
    }
    arguments
}

/// The PATH of the tests' process with `folder` in front of it.
pub(crate) fn path_with_first(folder: &Path) -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(folder.to_path_buf()).chain(std::env::split_paths(&path)))
        .unwrap()
        .into_string()
        .unwrap()
}

/// Puts a program at `program` that sleeps for the seconds of its argument, as `sleep` does,
/// so a test can run a command with the program's file name. Fails the test when the program
/// doesn't run.
///
/// The program is built with `cc` instead of copied from `/bin/sleep`. A copy of a system
/// program on macOS needs a new signature (`docs/facts.md`, macOS). The tests that ran the
/// re-signed copy passed on macOS 27 and timed out on the macos-15 runner of CI, as they do
/// on macOS 27 when the copy has no slice that the Mac can run. A Windows runner has no `cc`,
/// so the program, and each test that runs it, is macOS and Linux only.
#[cfg(unix)]
pub(crate) fn install_sleep(program: &Path) {
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    // A test that runs the program twice installs it twice, and the first may not have ended.
    // macOS kills every later start of a program file that was written over while it ran
    // (`docs/facts.md`, macOS), so the copy goes into a new file.
    match std::fs::remove_file(program) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => panic!("{error}"),
        _ => {}
    }
    std::fs::copy(built_sleep(), program).unwrap();
    // A shell that another test thread forks while the copy is open for writing holds that
    // file until it execs, and Linux refuses to start a program open for writing.
    let mut busy = 0;
    let output = loop {
        match Command::new(program).arg("0").output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy && busy < 50 => {
                busy += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => {
                break result.unwrap_or_else(|error| {
                    panic!("{} doesn't start: {error}", program.display())
                });
            }
        }
    };
    assert!(
        output.status.success(),
        "{} doesn't run: {}\n{}",
        program.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The sleep program of `install_sleep`, built once per run of the tests.
#[cfg(unix)]
fn built_sleep() -> &'static Path {
    use std::io::Write;
    use std::process::Stdio;
    use std::sync::OnceLock;

    const SOURCE: &str = "#include <stdlib.h>\n#include <unistd.h>\n\
        int main(int argc, char **argv) { sleep(argc > 1 ? atoi(argv[1]) : 0); return 0; }\n";
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        // Every test that installs the program copies this one file, so it outlives the test
        // that builds it.
        let path = shared_folder("sleep").join("sleep");
        let mut cc = Command::new("cc")
            .args(["-x", "c", "-o"])
            .arg(&path)
            .arg("-")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        cc.stdin
            .take()
            .unwrap()
            .write_all(SOURCE.as_bytes())
            .unwrap();
        assert!(
            cc.wait().unwrap().success(),
            "cc couldn't build the sleep program"
        );
        path
    })
}

/// `path` without the `\\?\` that `canonicalize` puts in front on Windows. Git, cmd and a
/// user's shell write a folder without it, and `git worktree add` and cmd refuse it.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) => PathBuf::from(plain),
        None => path,
    }
}

/// A new repo with one commit holding `files`.
pub(crate) fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = folder(name);
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "Test"]);
    git(&root, &["config", "user.email", "test@example.com"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    for (path, text) in files {
        write(&root, path, text);
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "first"]);
    root
}

/// A linked worktree of `repo` on a new branch, in a new folder.
pub(crate) fn worktree(repo: &Path, name: &str) -> PathBuf {
    let path = folder(name);
    std::fs::remove_dir(&path).unwrap();
    git(
        repo,
        &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()],
    );
    path
}

/// Writes `text` to `path` under `root`, with the folders it needs.
pub(crate) fn write(root: &Path, path: &str, text: &str) {
    write_bytes(root, path, text.as_bytes());
}

/// Writes `bytes` to `path` under `root`, with the folders it needs.
pub(crate) fn write_bytes(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Writes `text` to `path` under `root`, as `write` does, with the permission bits `mode`,
/// such as `0o755` for a program. Windows has no permission bits, and there the file keeps
/// the ones it gets. Returns the file's path.
// `mode` is read only on Unix.
#[cfg_attr(not(unix), allow(unused_variables))]
pub(crate) fn write_with_mode(root: &Path, path: &str, text: &str, mode: u32) -> PathBuf {
    write(root, path, text);
    let path = root.join(path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    path
}

/// Runs git in `root` without the user's config, and fails the test if git fails.
pub(crate) fn git(root: &Path, args: &[&str]) {
    git_output(root, args);
}

/// The short hash of the commit that HEAD names in `root`, as the toolbar shows it for a
/// detached HEAD.
pub(crate) fn short_head(root: &Path) -> String {
    let hash = git_output(root, &["rev-parse", "HEAD"]);
    String::from_utf8(hash).unwrap()[..crate::git::SHORT_HASH].to_string()
}

/// What git prints to standard output in `root`, without the user's config. Fails the test if
/// git fails.
fn git_output(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// How many generated cases a test checks: `small` by default, so the local run stays fast,
/// and `all` when the environment variable `RUTA_TEST_CASES` is `all`, as CI sets it. The
/// seeds stay fixed, so either count repeats the same cases.
pub(crate) fn cases(small: usize, all: usize) -> usize {
    cases_when(std::env::var("RUTA_TEST_CASES").ok().as_deref(), small, all)
}

/// `cases` for the value of the variable, or `None` when it is unset.
fn cases_when(variable: Option<&str>, small: usize, all: usize) -> usize {
    if variable == Some("all") { all } else { small }
}

/// A PNG file of `width` by `height` pixels in one color. Only the window tests use it, and
/// they are `cfg(unix)`.
#[cfg(unix)]
pub(crate) fn png(width: u32, height: u32, color: Rgb) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb([color.r, color.g, color.b]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// Types `text` into the view that has the keyboard as one input event, as an input method
/// commits its text. The window draws once for the text instead of once per character, so a
/// test whose check doesn't depend on single keys types its lines this way.
pub(crate) fn type_at_once(text: &str, cx: &mut VisualTestContext) {
    // A keystroke with an empty key matches no binding and sends no bytes from a terminal's
    // key handler, so GPUI hands its text to the input handler. `simulate_input` sends such
    // empty keys too, at both ends of its text.
    cx.update(|window, cx| {
        window.dispatch_keystroke(
            Keystroke {
                modifiers: gpui::Modifiers::default(),
                key: String::new(),
                key_char: Some(text.into()),
            },
            cx,
        )
    });
    cx.run_until_parked();
}

/// Types `line` at once into the view that has the keyboard and presses Enter.
pub(crate) fn type_line_at_once(line: &str, cx: &mut VisualTestContext) {
    type_at_once(line, cx);
    cx.simulate_keystrokes(&crate::test_keys("enter"));
}

#[cfg(unix)]
#[test]
fn a_sleep_program_installed_again_while_it_runs_still_runs() {
    let program = folder("sleep-again").join("claude");
    install_sleep(&program);
    let mut running = Command::new(&program).arg("60").spawn().unwrap();
    install_sleep(&program);
    running.kill().unwrap();
    running.wait().unwrap();
}

#[cfg(test)]
mod tests;
