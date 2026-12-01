# A local app bundle for notifications on macOS

On macOS, Ruta posts its notifications from `Ruta.app`, a bundle that `macos/bundle.sh` builds around the release binary with a bundle identifier and signs ad hoc (`codesign -s -`). Jan decided this on 2026-12-01. GPUI posts notifications through UNUserNotificationCenter, which works only for a bundled and signed app. It is the only option where the notification shows Ruta's name and a click comes back to Ruta, so the click can focus the terminal that rang.

An ad-hoc signature needs no certificate and no Apple account. On the day of the decision this kept the rule that version 1 has no installer and no code signing for distribution. ADR 0004 later shipped the same bundle in releases and changed its identifier from `local.ruta` to `io.github.janlonden.ruta`.

## Considered options

- **`notify-rust` with its default macOS backend** (`mac-notification-sys`). It works from a bare binary through the deprecated NSUserNotification, and it borrows another app's identity (Terminal or Finder) for the whole process. A click opens that app and doesn't reach Ruta.
- **`osascript -e 'display notification'`.** The notification shows as Script Editor, a click opens Script Editor, and macOS 15 shows nothing until the user allows notifications for Script Editor.
- **No notification on macOS**, only a Dock bounce and the attention mark. It needs no bundle, and it leaves the user no way to see from another app which terminal rang.

## Consequences

- Notifications need the app to be started with `open target/release/Ruta.app`. Started with `cargo run`, the app logs that notifications are off and only bounces the Dock icon. Since ADR 0004, the `Ruta.app` that `install.sh` installs from a release posts them too.
- macOS ties the notification permission to the bundle identifier. Changing the identifier asks for the permission again. Whether a rebuild with a new ad-hoc signature keeps the permission was not known on the day of the decision.
- Linux needs no bundle. GPUI posts through D-Bus, and `set_app_identity` gives the notification the name "Ruta".
