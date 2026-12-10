# One macOS archive for each kind of Mac

The release has `ruta-macos-arm64.tar.xz` for Apple Silicon and `ruta-macos-x86_64.tar.xz` for Intel Macs, in place of one archive with a universal binary. A universal binary holds the code of both architectures, so every Mac downloaded and kept twice the code it runs: in 0.6.1 the arm64 part was 27.6 MB and the x86_64 part 29.2 MB of a 57 MB app, in MB of 1,024 KB of 1,024 bytes. Jan decided this on 2026-12-10, as part of making Ruta smaller than its competitors.

`install.sh` picks the archive by the hardware, with `sysctl -n hw.optional.arm64`, and not by `uname -m`, because a shell under Rosetta reports `x86_64` on an Apple Silicon Mac.

## Consequences

- An installed Ruta updates by running the `install.sh` of the latest release (ADR 0007). So 0.6.1 and older installs get the archive for their Mac, and the release needs no archive under the old name `ruta-macos.tar.gz`.
- A Ruta.app copied from an Apple Silicon Mac to an Intel Mac doesn't start there.
- The release builds and bundles the app twice, once for each architecture.
