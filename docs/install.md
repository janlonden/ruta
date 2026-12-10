# Install Ruta

On a Mac, or on x86_64 or aarch64 Linux with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later):

    curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh

On macOS the script puts `Ruta.app` in `/Applications`, or in `~/Applications` when your account can't write to `/Applications`. On Linux it puts the binary in `~/.local/bin` and the launcher entry in `~/.local/share/applications`, or in `$XDG_BIN_HOME` and `$XDG_DATA_HOME/applications` when those are set. Linux needs a Vulkan driver, which desktop distributions install by default.

The app has an ad-hoc signature and Apple hasn't notarized it. The script downloads it with curl, which doesn't mark the file as downloaded, so macOS opens it without a warning. `docs/adr/0004-releases-with-an-install-script.md` has the reasons for this setup.

The app needs macOS 12 or newer. The script installs the app for your Mac's processor, Apple Silicon or Intel, also when the shell runs under Rosetta. An app copied from an Apple Silicon Mac doesn't start on an Intel Mac. Jan tests Ruta only on Apple Silicon, so the Intel build is built and untested.

On Windows 11, in PowerShell:

    irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex

The script puts `ruta.exe` in `%LOCALAPPDATA%\Programs\Ruta` and the shortcut `Ruta.lnk` in the Start menu, and doesn't change PATH. Start Ruta from the Start menu. The shortcut carries Ruta's AppUserModelID, so Windows shows Ruta's name and icon on its notifications. `ruta.exe` is unsigned. `Invoke-RestMethod` doesn't mark the file as downloaded, so SmartScreen doesn't check it. `docs/adr/0006-a-windows-release-with-a-powershell-install-script.md` has the reasons.

The Windows release is an x86_64 build. Windows on Arm runs it through emulation, and the script installs it there too. Jan tests Ruta only on x86_64 Windows.

## Update

Running the command again updates Ruta to the latest release. A Ruta that the command installed checks GitHub for a newer release at launch and once a day, and offers to run the command for you in a new terminal. `check-for-updates = false` in the config file turns the check off. On Windows the command also works while Ruta runs. The script renames the running `ruta.exe` to `ruta.exe.old`, or to `ruta.exe.old-1`, `ruta.exe.old-2` and so on while an older one still runs, and the next start of Ruta uses the new version. The terminals keep running in the old shell host, which runs from the renamed file until its last terminal ends, and a start of Ruta after that deletes the file.

## Uninstall

To uninstall, delete the app and, if you want, its config and saved windows. The commands below use the default folders:

    # macOS
    rm -rf /Applications/Ruta.app ~/.config/ruta ~/Library/Application\ Support/ruta

    # Linux
    rm -rf ~/.local/bin/ruta ~/.local/share/applications/ruta.desktop ~/.config/ruta ~/.local/state/ruta

On Windows, the first command ends the installed Ruta and the shell host that keeps its terminals running, with the terminals in it, because Windows can't delete a running program. It ends only the processes that run from the install folder, so a Ruta that you built from source keeps running. The last command removes the registry key with Ruta's AppUserModelID, which Ruta writes so that Windows can show its notifications:

    Get-Process ruta -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$env:LOCALAPPDATA\Programs\Ruta\*" } | Stop-Process
    Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\Ruta", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Ruta.lnk"
    Remove-Item -Recurse "$env:APPDATA\ruta", "$env:LOCALAPPDATA\ruta"
    Remove-Item -Recurse HKCU:\Software\Classes\AppUserModelId\io.github.janlonden.ruta

If you answered "Turn on" to "Turn on Claude Code's notifications in Ruta", Claude Code's settings still hold Ruta's hook. Outside Ruta the hook prints nothing, but you can remove it. Open `~/.claude/settings.json`, or `settings.json` in `CLAUDE_CONFIG_DIR` when you set it, and under `"hooks"` and `"Notification"` delete the entry whose `"command"` checks `RUTA` and prints a `terminalSequence`. When the `"Notification"` list is then empty, you can delete it too.

## Build from source

Other machines build Ruta from source. It needs a Rust toolchain that supports the 2024 edition.

    cargo run --release

On macOS, a bare binary can't post notifications. `macos/bundle.sh` builds `Ruta.app` with the app icon, and `macos/README.md` explains it:

    macos/bundle.sh
    open target/release/Ruta.app

On Linux, the build needs the development packages of fontconfig, freetype, Vulkan, Wayland, X11, xcb and xkbcommon. `linux/Dockerfile` lists them for Debian. `linux/README.md` builds, tests and runs Ruta in a container under X11 and Wayland.

On Windows, the build needs Rust's `x86_64-pc-windows-msvc` toolchain, which `rustup` installs by default, and the Visual Studio Build Tools with the "Desktop development with C++" workload. That workload brings the MSVC linker and the Windows SDK. The SDK has `rc.exe`, which embeds GPUI's manifest and Ruta's icon and version in the binary, and `fxc.exe`, which a release build uses for the shaders. The sidebar runs `git`, so Git for Windows must be on PATH. Run the build in PowerShell:

    cargo run --release

A terminal runs PowerShell 7 (`pwsh.exe`) when it is on PATH, and Windows PowerShell otherwise.
