# Ruta's shell integration for fish (docs/adr/0013-shell-integration-injected-into-zsh-bash-and-fish.md).
# Ruta starts fish with the folder above this file's first in XDG_DATA_DIRS, so fish reads
# this file with the vendor configuration, before the user's config.fish. It gives
# XDG_DATA_DIRS its value from before Ruta, and adds the event handlers that print the
# OSC 133 marks and the folder.

if set -q RUTA_FISH_XDG_DATA_DIRS
    set -gx XDG_DATA_DIRS "$RUTA_FISH_XDG_DATA_DIRS"
    set -e RUTA_FISH_XDG_DATA_DIRS
else
    set -e XDG_DATA_DIRS
end

# fish 4.0 and later print the marks themselves, with the exit status, unless the feature
# mark-prompt is off. `status test-feature` returns 1 for a feature that is off, and 2 for one
# that this fish doesn't know, as fish before 4.0.6 doesn't know mark-prompt.
function __ruta_fish_marks_itself
    string match -qr '^[0-3]\.' -- $version; and return 1
    status test-feature mark-prompt 2>/dev/null
    test $status -ne 1
end

if status is-interactive; and not __ruta_fish_marks_itself
    function __ruta_prompt_start --on-event fish_prompt
        printf '\033]133;A\007'
    end

    function __ruta_command_start --on-event fish_preexec
        printf '\033]133;C\007'
    end

    # fish emits fish_postexec only after a command line that ran, so a prompt after an
    # empty line prints no end mark.
    function __ruta_command_end --on-event fish_postexec
        printf '\033]133;D;%s\007' $status
    end
end

# The folder goes in OSC 7 at each prompt, so that the window needn't ask the system for it
# while the shell waits there. The URL escape covers a `%` and the control characters, which
# would end the sequence. fish's own report of the folder may come too, which does no harm.
if status is-interactive
    function __ruta_report_folder --on-event fish_prompt
        printf '\033]7;file://%s%s\007' $hostname (string escape --style=url -- $PWD)
    end
end

functions -e __ruta_fish_marks_itself
