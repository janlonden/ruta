# Releasing

A tag such as `v0.2.0` makes `.github/workflows/release.yml` build and publish a GitHub Release. `docs/adr/0004-releases-with-an-install-script.md` and `docs/adr/0006-a-windows-release-with-a-powershell-install-script.md` have the reasons for the setup.

1. Set the new version in `Cargo.toml` and in both version strings of `macos/Info.plist`, then run `cargo build` so `Cargo.lock` follows. `build.rs` takes the version of `ruta.exe` from `Cargo.toml`.
2. Run the three commands of the gate in `docs/rust-standards.md`.
3. Commit, tag and push:

        git commit -am "Ruta 0.2.0"
        git tag v0.2.0
        git push origin main v0.2.0

The workflow first checks that the tag names the version in `Cargo.toml` and `macos/Info.plist`, and stops when they differ. It then creates a draft release with `install.sh` and `install.ps1`, builds `Ruta.app` on macOS, the binary on Linux and `ruta.exe` on Windows, and uploads each archive with its checksum. The Windows archive is `ruta-windows-x86_64.zip`. A release build on Windows compiles GPUI's shaders with `fxc.exe` from the Windows SDK, which the `windows-latest` runner has. When all three builds are done, it publishes the release and marks it the latest, so `releases/latest/download/install.sh` and `install.ps1` serve the new version. The workflow sets `RUTA_INSTALLED` for every build, which the compiler reads, so each archive holds an Installed Ruta that checks for an Update. A build without it, such as `cargo build --release` on your machine, makes no request (`docs/design.md`, Updates). The first full test of updates is the release after the one that adds them, because the releases before that one don't check for an Update.

When a build fails, delete the draft release and the tag on GitHub, fix the problem, and push the tag again.
