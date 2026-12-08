# A Windows release with a PowerShell install script

Ruta ships for Windows the way ADR 0004 ships it for macOS and Linux: one command that pipes a script from the latest GitHub Release into the shell. On Windows the command is `irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex`. The script downloads `ruta-windows-x86_64.zip`, checks its SHA-256 checksum, puts `ruta.exe` in `%LOCALAPPDATA%\Programs\Ruta`, and adds a Start menu shortcut that carries Ruta's AppUserModelID (`io.github.janlonden.ruta`), so its notifications show Ruta's name and icon. It doesn't change PATH. Jan decided this on 2026-12-02.

The exe is unsigned. A file that `Invoke-RestMethod` downloads gets no Mark of the Web, so SmartScreen doesn't check it, for the same reason that Gatekeeper doesn't check what curl downloads on macOS.

Windows 11 is the supported version. Windows 10 may work and is untested. Releases exist for x86_64 only. Windows on Arm runs the x86_64 build through emulation or builds Ruta from source.

## Considered options

- **A zip to download in the browser.** The browser adds the Mark of the Web, and SmartScreen warns about the unsigned exe on its first start.
- **An MSI or MSIX installer.** MSIX needs a signature. Both add a packaging tool to the release for what a script does in a few lines.
- **winget or Scoop.** Each needs a manifest in a repository that Jan doesn't control. Either can come later and point at the same zip.
- **Code signing.** Azure Trusted Signing costs about 10 dollars a month, and an OV or EV certificate costs more. Jan can add it later without changing the install command.

## Consequences

- Before the first Windows release, a run on a real Windows machine confirms that SmartScreen stays quiet for the downloaded exe.
- `build.rs` embeds the checked-in `windows/icon.ico` in the exe through `embed-resource`. `windows/README.md` says how to make the icon by hand from `macos/icon.png`. `embed-resource` is a plain build dependency, and it does nothing when the target isn't Windows.
- A release build on Windows needs `fxc.exe` from the Windows SDK, because GPUI compiles its shaders at build time there. The `windows-latest` runner has it.
- Uninstalling means deleting the folder, the shortcut, the config and state folders, and the AppUserModelID key that GPUI writes under `HKCU\Software\Classes\AppUserModelId`. `docs/install.md` lists them.
