# Ruta.app on macOS

macOS posts notifications only for an app bundle. `bundle.sh` builds the release binary and writes `target/release/Ruta.app` around it, with the bundle identifier `io.github.janlonden.ruta`, the name "Ruta" and the icon. It signs the bundle ad hoc with `codesign --force -s -`, which needs no certificate and no Apple account. `docs/adr/0003-a-local-app-bundle-for-notifications-on-macos.md` has the reasons.

Given a binary, `bundle.sh` wraps that one and builds nothing. The release workflow gives it the Apple Silicon build and then the Intel build, and packs each app in an archive of its own.

## Build and start

    macos/bundle.sh
    open target/release/Ruta.app

The first notification makes macOS ask whether Ruta may post notifications. System Settings, Notifications, Ruta changes the answer later.

## Permissions for terminal programs

macOS asks for the microphone, the camera and control of other apps on behalf of the app that runs a program, so Claude Code's voice mode in a Ruta terminal asks as Ruta. macOS asks only when the app's `Info.plist` gives a reason, and without one it turns the request down without asking. `Info.plist` has `NSMicrophoneUsageDescription`, `NSCameraUsageDescription` and `NSAppleEventsUsageDescription` for that reason. Add another usage description when a program run in Ruta needs a permission that isn't listed.

macOS stores the answer against the ad hoc signature, which changes with each build. After `bundle.sh` runs, macOS may ask again. System Settings, Privacy & Security changes an answer later.

## The icon

`icon.svg` is the icon. It has white lines on a dark plate, which has the window background of dark mode, `#151516`. The Dock shows the same icon in light and in dark mode.

`icon.png` is `icon.svg` at 1024 pixels, drawn by a browser. `bundle.sh` scales it with `sips` to the ten files of an iconset, and `iconutil` packs them into `Contents/Resources/Ruta.icns`, which `Info.plist` names. Both tools are part of macOS. `sips` can draw `icon.svg` too, but it leaves out the shadow under the lines.

`site/logo.svg` has the same lines without the plate, for the site and the README. A change to the lines of `icon.svg` goes into `site/logo.svg` too.

A change to `icon.svg` needs a new `icon.png`. Draw the SVG file on a canvas of 1024 by 1024 pixels in a browser and save the canvas as a PNG file.

A new `icon.png` needs a new `windows/icon.ico`. `windows/README.md` says how to make it.

## Without the bundle

`cargo run` starts the bare binary. It runs as before, posts no notifications, and prints `ruta: notifications are off` at launch. A bell in a terminal of a window that isn't active still gives the attention mark and bounces the Dock icon once.

## Claude Code

By default Claude Code sends nothing to a terminal it doesn't recognise, and it doesn't recognise Ruta. The palette's "Turn on Claude Code's notifications in Ruta" adds a Notification hook to its settings, such as `~/.claude/settings.json`, which sends Ruta a notification sequence when Claude Code waits for the user (`docs/design.md`, "Claude Code's notifications").
