# Releasing

A tag such as `v0.2.0` makes `.github/workflows/release.yml` build and publish a GitHub Release. `docs/adr/0004-releases-with-an-install-script.md` and `docs/adr/0006-a-windows-release-with-a-powershell-install-script.md` have the reasons for the setup.

1. List the branches that hold work outside `main`, and tell Jan what each one holds and whether the release should wait for it. A finished fix once stayed on its branch through a release because its ticket didn't say that it was built:

        git branch --no-merged main --format='%(refname:short)' | grep -vE '^(prototype/|gh-pages$)'

2. Set the new version in `Cargo.toml`, in both version strings of `macos/Info.plist` and in the three places `site/index.html` names it (the version link, its release link and the footer), then run `cargo build` so `Cargo.lock` follows. `build.rs` takes the version of `ruta.exe` from `Cargo.toml`.
3. Write the release notes in `docs/releases/<version>.md`, such as `docs/releases/0.2.0.md`. They list what a user notices since the last release, grouped under headings, from `git log --no-merges v<last version>..`. The files of earlier releases show the form. When `VERSION` in `src/shell_host/protocol.rs` changed since the last release (`git diff v<last version>.. -- src/shell_host/protocol.rs`), the notes say so: the restart after the update ends every terminal, because the new Ruta can't talk to the old shell host (`docs/design.md`, Updates).
4. Read `README.md` and `site/index.html` against the notes. Each describes what the notes list, and neither still names behavior that the release removed or changed, such as a setting that went away or a step it made needless. After 0.6.0 both still told users to make Claude Code ring the bell, which 0.6.0 removed. The notes of the releases since the README and the page last changed (`git log -1 -- README.md site/index.html`) count too. The sizes that both show for Ruta, and the version they name, match the release's row in `docs/performance.md`, Size. A release that changes the second number of the version, such as 0.8.0, also gets a row under Tests and under Speed there, measured before the release.
5. Run `./check.sh`, which runs the gate on the Mac and in the Linux container, and clippy for Windows (`docs/rust-standards.md`).
6. Commit, tag and push:

        git add docs/releases/0.2.0.md
        git commit -am "Ruta 0.2.0"
        git tag v0.2.0
        git push origin main v0.2.0

The workflow first checks that the tag names the version in `Cargo.toml` and `macos/Info.plist`, and that the notes file of that version exists. It stops when one of these fails. The notes file becomes the text of the release. It then creates a draft release with `install.sh` and `install.ps1`, builds a `Ruta.app` for Apple Silicon and one for Intel on macOS, the binaries for x86_64 and aarch64 on Linux and `ruta.exe` on Windows, and uploads each archive with its checksum. The macOS archives are `ruta-macos-arm64.tar.xz` and `ruta-macos-x86_64.tar.xz`, and the Windows archive is `ruta-windows-x86_64.zip`. Before a build uploads its archive, it unpacks it and checks the archive and the app or binary in it against their budgets in `BUDGETS` at the top of `release.yml`. The build fails when one goes over, and its log prints each size and its budget. Raise a budget only as a decision about Ruta's size, in a commit that says why. A release build on Windows compiles GPUI's shaders with `fxc.exe` from the Windows SDK, which the `windows-latest` runner has. The gate of `check.yml` runs next to the builds, with the Windows tests that `./check.sh` leaves out. When the gate and all builds have passed, it publishes the release and marks it the latest, so `releases/latest/download/install.sh` and `install.ps1` serve the new version. The workflow sets `RUTA_INSTALLED` for every build, which the compiler reads, so each archive holds an Installed Ruta that checks for an Update. A build without it, such as `cargo build --release` on your machine, makes no request (`docs/design.md`, Updates). The first full test of updates is the release after the one that adds them, because the releases before that one don't check for an Update.

Push `main` and the tag in one command. `check.yml` skips the gate on `main` for a commit whose message starts with "Ruta 0.", because the tag's run has it, so a release commit without its tag stays untested. GitHub still lists that run of `check.yml`, as skipped. Version 1.0 needs that text changed in `check.yml`.

When the gate or a build fails, the release stays a draft. Run the failed jobs again on GitHub when the failure has nothing to do with the code. Otherwise, delete the draft release and the tag on GitHub, fix the problem, and push the tag again.

## The site

`site/` holds the page at https://janlonden.github.io/ruta/. After a release that changes how Ruta looks, make the images again and build the site. `site/shots.sh --gif` runs your Claude Code for the GIF, so it runs only on your Mac. `site/publish.sh` replaces the branch `gh-pages` with one commit that holds the page and the images, and prints the push:

    site/shots.sh --gif
    site/publish.sh

Push `gh-pages` only after you have looked at `site/shots/ruta.gif`, because the agents' answers differ on each run. `publish.sh` stops when `site/index.html` names another version than `Cargo.toml`.

`site/claude-waits.png` is the one screenshot in `main`: a frame of the 0.7.0 GIF where a real Claude Code session waits with the yellow dot, and the page rings that dot. A new GIF doesn't replace it, because which agent finishes first differs on each run. Replace it by hand when Ruta's window looks different: pick a frame in `site/shots/gif` with the dot, scale it as the GIF does with `ffmpeg -i <frame> -vf scale=960:-1:flags=lanczos site/claude-waits.png`, and move the ring's `left` and `top` and the figure's `--fx` and `--fy` in `site/index.html` to the dot.
