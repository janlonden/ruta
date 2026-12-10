# Releases with an install script and an ad-hoc signed bundle

People install Ruta with one command that pipes `install.sh` from the latest GitHub Release into `sh`. The script downloads a prebuilt archive for the machine, checks its SHA-256 checksum, and installs it: `Ruta.app` in `/Applications` on macOS, and the binary in `~/.local/bin` with a desktop entry on Linux. Releases exist for Apple Silicon Macs and for x86_64 Linux. Jan decided this on 2026-12-01.

The macOS bundle keeps the ad-hoc signature of ADR 0003, so a release needs no Apple Developer account. curl doesn't set the quarantine attribute on what it downloads, and tar doesn't add it to what it unpacks, so Gatekeeper doesn't check the app. Apple Silicon needs a signature on every binary, and an ad-hoc signature is enough.

The bundle identifier changed from `local.ruta` to `io.github.janlonden.ruta`, because a bundle on other people's Macs should name its source.

## Considered options

- **A Homebrew cask.** Homebrew quarantines the apps it installs, and Homebrew 5.0 deprecated the `--no-quarantine` flag. Gatekeeper then blocks an app that Apple hasn't notarized on its first launch. Notarizing needs the Apple Developer Program, which costs 99 dollars a year. The official cask repository also disables casks that fail Gatekeeper from September 2026.
- **`cargo install --git`.** It needs no release, but it needs a Rust toolchain and, on Linux, the development packages. On macOS it installs a bare binary, which posts no notifications and has no icon.
- **A DMG or zip to download in the browser.** The browser sets the quarantine attribute, and Gatekeeper blocks the ad-hoc signed app until the user allows it in System Settings.

## Consequences

- Some people won't pipe a script into `sh` or run an app that Apple hasn't notarized. Signing with a Developer ID and notarizing would remove both doubts and would allow a Homebrew cask. Jan can add them later without changing the install command.
- The checksum comes from the same release as the archive. It catches a broken download, not a changed release.
- Ruta has no auto-update. Running the install command again installs the latest release. ADR 0007 replaces this: an installed Ruta now checks for an update and runs the install command in a terminal.
- An Intel Mac or an arm64 Linux machine builds Ruta from source. Jan changed this on 2026-12-07: releases now also cover Intel Macs, through one universal `Ruta.app` for both kinds of Mac, and aarch64 Linux, so both install with `install.sh`. The decision for an install script stays. ADR 0014 replaced the universal `Ruta.app` with one archive for each kind of Mac.
- macOS asks once more for the notification permission, because the bundle identifier changed.
- If a future macOS checks files that curl downloads, the install command stops working for Macs, and the release needs a Developer ID signature and notarization.
