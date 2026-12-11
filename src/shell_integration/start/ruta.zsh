# Ruta's shell integration for zsh (docs/adr/0013-shell-integration-injected-into-zsh-bash-and-fish.md).
# Ruta starts zsh with ZDOTDIR set to the folder of this file, so zsh reads it in place of the
# user's .zshenv. It gives ZDOTDIR its value from before Ruta, reads the user's .zshenv, and
# adds the hooks that print the OSC 133 marks and the folder. zsh looks up .zprofile, .zshrc
# and .zlogin in ZDOTDIR as this file leaves it, so it reads the user's own.

if [[ -n "${RUTA_ZSH_ZDOTDIR+set}" ]]; then
    ZDOTDIR=$RUTA_ZSH_ZDOTDIR
    builtin unset RUTA_ZSH_ZDOTDIR
else
    builtin unset ZDOTDIR
fi

if [[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]]; then
    builtin source "${ZDOTDIR:-$HOME}/.zshenv"
fi

if [[ -o interactive ]]; then
    # Set by the hook before a command, so that a prompt after an empty line prints no end mark.
    typeset -g __ruta_command_ran=

    __ruta_precmd() {
        local ruta_status=$?
        if [[ -n $__ruta_command_ran ]]; then
            builtin printf '\033]133;D;%s\007' "$ruta_status"
            __ruta_command_ran=
        fi
        builtin printf '\033]133;A\007'
        # The folder goes in OSC 7, so that the window needn't ask the system for it while the
        # shell waits here. A `%` is escaped as the URL wants it. A control character would end
        # the sequence, so a folder with one goes unreported, and the window asks the system.
        if [[ $PWD != *[[:cntrl:]]* ]]; then
            builtin printf '\033]7;file://%s%s\007' "$HOST" "${PWD//\%/%25}"
        fi
    }

    __ruta_preexec() {
        __ruta_command_ran=1
        builtin printf '\033]133;C\007'
    }

    # The hooks go in before the user's .zshrc adds any, so the end mark reads the command's
    # status before another hook runs.
    builtin autoload -Uz add-zsh-hook
    add-zsh-hook precmd __ruta_precmd
    add-zsh-hook preexec __ruta_preexec
fi
