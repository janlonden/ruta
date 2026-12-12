# Ruta's shell integration for bash (docs/adr/0013-shell-integration-injected-into-zsh-bash-and-fish.md).
# Ruta starts bash with --posix and ENV set to this file. An interactive bash in POSIX mode
# reads only the file that ENV names, at a login too. So this file turns POSIX mode off, reads
# the startup files that bash would have read (INVOCATION in bash(1)), and adds the hooks that
# print the OSC 133 marks and the folder. It runs in bash 3.2, the bash of macOS.

if [ -n "${RUTA_BASH_INJECT+set}" ]; then
    builtin set +o posix
    # POSIX mode turns inherit_errexit on, and turning POSIX mode off leaves it on. bash 3.2
    # has no such option.
    builtin shopt -u inherit_errexit 2>/dev/null
    __ruta_flags=" $RUTA_BASH_INJECT "
    builtin unset ENV RUTA_BASH_INJECT
    if [ -n "${RUTA_BASH_ENV+set}" ]; then
        builtin export ENV="$RUTA_BASH_ENV"
        builtin unset RUTA_BASH_ENV
    fi
    # POSIX mode names ~/.sh_history when the environment names no history file. bash reads
    # the history after this file.
    if [[ $__ruta_flags == *" histfile "* ]]; then
        HISTFILE=$HOME/.bash_history
    fi
    if builtin shopt -q login_shell; then
        if [[ $__ruta_flags != *" noprofile "* ]]; then
            if [ -r /etc/profile ]; then
                builtin source /etc/profile
            fi
            for __ruta_file in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
                if [ -r "$__ruta_file" ]; then
                    builtin source "$__ruta_file"
                    break
                fi
            done
        fi
    elif [[ $__ruta_flags != *" norc "* ]]; then
        # The system's bashrc is built into bash, so it differs between systems. Debian,
        # Ubuntu and Arch build in /etc/bash.bashrc, and Void /etc/bash/bashrc. macOS and
        # Fedora build in none.
        for __ruta_file in /etc/bash.bashrc /etc/bash/bashrc; do
            if [ -r "$__ruta_file" ]; then
                builtin source "$__ruta_file"
                break
            fi
        done
        __ruta_file=${RUTA_BASH_RCFILE:-$HOME/.bashrc}
        if [ -r "$__ruta_file" ]; then
            builtin source "$__ruta_file"
        fi
    fi
    builtin unset __ruta_file __ruta_flags RUTA_BASH_RCFILE
fi

if [[ $- == *i* && -z ${__ruta_hooks-} ]]; then
    __ruta_hooks=1
    # bash 4.4 and later print PS0 after they read a command line that isn't empty and before it
    # runs, also for a line that is only a subshell, such as `(exit 3)`, which runs no DEBUG
    # trap. `\#` in a prompt string counts those lines, so a prompt prints the end mark only
    # when the count moved. An older bash keeps the DEBUG trap.
    if ((BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4))); then
        __ruta_number_prompt='\#'
        __ruta_last_number=${__ruta_number_prompt@P}
        PS0='\e]133;C\a'${PS0-}
    else
        __ruta_number_prompt=
    fi
    # Set while the prompt waits for a command line, so that the commands of PROMPT_COMMAND
    # don't count as the user's.
    __ruta_at_prompt=
    # Set once a command of the user's started, so that a prompt after an empty line prints no
    # end mark.
    __ruta_command_ran=

    # Runs first in PROMPT_COMMAND, so it reads the status of the user's command.
    __ruta_precmd() {
        local ruta_status=$?
        __ruta_at_prompt=
        if [[ -n $__ruta_number_prompt ]]; then
            local ruta_number=${__ruta_number_prompt@P}
            if [[ $ruta_number != "$__ruta_last_number" ]]; then
                __ruta_last_number=$ruta_number
                __ruta_command_ran=1
            fi
        fi
        if [[ -n $__ruta_command_ran ]]; then
            builtin printf '\033]133;D;%s\007' "$ruta_status"
            __ruta_command_ran=
        fi
        builtin printf '\033]133;A\007'
        # The folder goes in OSC 7, so that the window needn't ask the system for it while the
        # shell waits here. A `%` is escaped as the URL wants it. A control character would end
        # the sequence, so a folder with one goes unreported, and the window asks the system.
        if [[ $PWD != *[[:cntrl:]]* ]]; then
            builtin printf '\033]7;file://%s%s\007' "$HOSTNAME" "${PWD//\%/%25}"
        fi
        return $ruta_status
    }

    # Runs last in PROMPT_COMMAND.
    __ruta_prompt_shown() {
        local ruta_status=$?
        __ruta_at_prompt=1
        return $ruta_status
    }

    # The DEBUG trap runs before each simple command, so the first one after the prompt is
    # the start of the user's command line. The trap of the user's from before runs after it.
    __ruta_preexec() {
        if [[ -n $__ruta_at_prompt && $BASH_COMMAND != __ruta_precmd ]]; then
            __ruta_at_prompt=
            __ruta_command_ran=1
            builtin printf '\033]133;C\007'
        fi
        if [[ -n $__ruta_user_debug_trap ]]; then
            builtin eval "$__ruta_user_debug_trap"
        fi
    }

    if [[ -z $__ruta_number_prompt ]]; then
        # `trap -p` prints the trap as trap -- '<command>' DEBUG, with the command quoted.
        __ruta_user_debug_trap=$(builtin trap -p DEBUG)
        __ruta_user_debug_trap=${__ruta_user_debug_trap#trap -- }
        __ruta_user_debug_trap=${__ruta_user_debug_trap% DEBUG}
        builtin eval "__ruta_user_debug_trap=${__ruta_user_debug_trap:-''}"
        builtin trap '__ruta_preexec' DEBUG
    fi

    # bash 5.1 and later run each element of a PROMPT_COMMAND array.
    if [[ $(builtin declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a"* ]]; then
        PROMPT_COMMAND=(__ruta_precmd "${PROMPT_COMMAND[@]}" __ruta_prompt_shown)
    else
        PROMPT_COMMAND="__ruta_precmd${PROMPT_COMMAND:+
$PROMPT_COMMAND}
__ruta_prompt_shown"
    fi
fi
