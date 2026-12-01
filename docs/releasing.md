# Releasing

A tag such as `v0.2.0` makes `.github/workflows/release.yml` build and publish a GitHub Release. `docs/adr/0004-releases-with-an-install-script.md` has the reasons for the setup.

1. Set the new version in `Cargo.toml` and in both version strings of `macos/Info.plist`, then run `cargo build` so `Cargo.lock` follows.
2. Run the three commands of the gate in `docs/rust-standards.md`.
3. Commit, tag and push:

        git commit -am "Ruta 0.2.0"
        git tag v0.2.0
        git push origin main v0.2.0

The workflow first checks that the tag names the version in `Cargo.toml` and `macos/Info.plist`, and stops when they differ. It then creates a draft release with `install.sh`, builds `Ruta.app` on macOS and the binary on Linux, and uploads each archive with its checksum. When both builds are done, it publishes the release and marks it the latest, so `releases/latest/download/install.sh` serves the new version.

When a build fails, delete the draft release and the tag on GitHub, fix the problem, and push the tag again.
