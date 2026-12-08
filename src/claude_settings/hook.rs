//! Ruta's Notification hook in Claude Code's settings: the command for each shell that Claude
//! Code runs it in (`docs/facts.md`, Claude Code in Ruta and in tests). This module is in the
//! pure core.

use serde_json::Value;

/// The key of the list of hooks in an entry of the settings file's `hooks.Notification`.
const ENTRY_HOOKS: &str = "hooks";

/// A Notification hook that prints OSC 777 with Claude Code's title and message, only in a
/// shell that Ruta started, which has `RUTA` set. Elsewhere it prints nothing and exits with
/// 0, so another terminal keeps its own notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hook {
    /// The command, which Ruta also recognises its hook by.
    pub(crate) command: &'static str,
    /// The hook's `shell` key, or `None` for Claude Code's default shell.
    shell: Option<&'static str>,
}

impl Hook {
    /// The hook for `sh`, which runs it on macOS and Linux. A machine may lack `jq`, so `sed`
    /// takes each field's text as JSON writes it, escapes and all, and the hook puts that text
    /// into its own JSON string unchanged. An absent `title` leaves the title empty, and Ruta
    /// then shows the terminal's title.
    ///
    /// OSC 777 ends the title at its first `;`, so a `;` in the title becomes `,`. Claude Code
    /// drops a sequence over 4096 bytes (`docs/facts.md`, Claude Code in Ruta and in tests), so
    /// the hook keeps the first 800 bytes of the title's JSON text, room for 200 letters, and
    /// 3200 of the message's, more than the 1,000 letters that Ruta shows. A JSON escape
    /// decodes to fewer bytes than it has, so the sequence stays under 4096 bytes. The bytes
    /// of an escape or a letter that the cut splits go too, so the output stays JSON in UTF-8.
    /// `LC_ALL=C` makes `sed` and `cut` count bytes.
    pub(crate) const SH: Hook = Hook {
        command: r#"i=$(cat); [ -n "$RUTA" ] || exit 0; export LC_ALL=C; u=$(printf '[\300-\367]|[\340-\367][\200-\277]|[\360-\367][\200-\277]{2}'); f() { printf '%s' "$i" | sed -n -E 's/.*"'"$1"'"[[:space:]]*:[[:space:]]*"(([^"\\]|\\.)*)".*/\1/p' | cut -b "1-$2" | sed -E -e 's/^(([^\\]|\\.)*)\\(u[0-9a-fA-F]{0,3})?$/\1/' -e "s/($u)\$//"; }; printf '{"terminalSequence":"\\u001b]777;notify;%s;%s\\u0007"}\n' "$(f title 800 | tr ';' ,)" "$(f message 3200)""#,
        shell: None,
    };

    /// The hook for PowerShell, which runs it on Windows. Git Bash, Claude Code's first choice
    /// there, may be missing (`docs/facts.md`, Claude Code in Ruta and in tests). The hook
    /// reads its input as UTF-8 and writes a letter outside ASCII as a JSON escape, so the
    /// console's code page doesn't matter. It cuts the title and the message as `SH` does,
    /// and its output is ASCII, so it counts characters. A cut can't leave half of a letter
    /// that UTF-16 writes in two escapes either.
    pub(crate) const POWERSHELL: Hook = Hook {
        command: r#"$i = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.Encoding]::UTF8).ReadToEnd(); if (-not $env:RUTA) { exit 0 }; function f($k, $n) { if ($i -match ('"' + $k + '"\s*:\s*"((?:[^"\\]|\\.)*)"')) { $t = -join ($Matches[1].ToCharArray() | ForEach-Object { if ([int]$_ -gt 127) { '\u{0:x4}' -f [int]$_ } else { $_ } }); if ($t.Length -gt $n) { $t = $t.Substring(0, $n) -replace '^((?:[^\\]|\\.)*)\\(?:u[0-9a-fA-F]{0,3})?$', '$1' -replace '^((?:[^\\]|\\.)*)\\ud[89ab][0-9a-f]{2}$', '$1' }; $t } }; '{"terminalSequence":"\u001b]777;notify;' + ((f title 800) -replace ';', ',') + ';' + (f message 3200) + '\u0007"}'"#,
        shell: Some("powershell"),
    };

    /// The hook that Ruta writes on this platform.
    pub(crate) const OF_THIS_PLATFORM: Hook = if cfg!(windows) {
        Hook::POWERSHELL
    } else {
        Hook::SH
    };

    /// The hook's entry in the settings file's `hooks.Notification` list, as JSON text. It has
    /// no matcher, so it runs for every notification, and it isn't `async`, because Claude Code
    /// ignores the `terminalSequence` of a hook in the background.
    pub(crate) fn entry(&self) -> String {
        let command = Value::from(self.command);
        let shell = self
            .shell
            .map_or_else(String::new, |shell| format!(r#", "shell": "{shell}""#));
        format!(r#"{{"{ENTRY_HOOKS}": [{{"type": "command", "command": {command}{shell}}}]}}"#)
    }

    /// Whether `notification`, the settings file's `hooks.Notification` list, holds the hook.
    /// Ruta knows its hook by the command alone, so an entry that the user changed otherwise
    /// still counts.
    pub(crate) fn is_in(&self, notification: &[Value]) -> bool {
        notification
            .iter()
            .filter_map(|entry| entry.get(ENTRY_HOOKS)?.as_array())
            .flatten()
            .any(|hook| hook.get("command").and_then(Value::as_str) == Some(self.command))
    }
}

#[cfg(test)]
mod tests;
