# Shell integration injected into zsh, bash and fish

On macOS and Linux, Ruta starts zsh, bash and fish so that they read a startup file of Ruta's before the user's own files. The file prints OSC 133 marks around each prompt and command, and the mark at a command's end carries its exit code, which colors the ended mark. Since 2026-12-11 each prompt also prints the folder in OSC 7, which lets the window stop asking the OS for the folder while the shell waits at its prompt (ADR 0005). zsh gets it through `ZDOTDIR`, bash through `--posix` and `ENV`, and fish through `XDG_DATA_DIRS`, as Ghostty does. This extends ADR 0005, which gave only the Windows shells an integration, and only for the folder. Jan decided this on 2026-12-07.

The shell host writes the three files at its start into a folder next to its socket, which only the user can open, because Ruta is one program file without a folder of resources. `shell-integration = false` in the config file turns the integration off.

## Considered options

- **Reading OSC 133 only from prompts that print it**, such as starship, oh-my-posh and fish 4. Ruta changes nothing in the shell, and nothing of the user's startup can break. But zsh and bash print no marks by themselves, so most users would never see a red mark until they set up a prompt tool. Ruta reads these marks anyway, so a prompt that prints them counts with or without the integration.
- **A line in the user's startup files**, as Windows Terminal and iTerm2 document. It works only once each user adds it, as ADR 0005 found for PowerShell.
- **bash with `--rcfile` or `--init-file`**, as VS Code does. It reaches bash 3.2 too, but bash reads the file only as a shell without a login. Ruta starts the login shell, so it would have to drop `-l` and read the profile files itself, and the shell would then not be a login shell: `logout` fails and `~/.bash_logout` doesn't run. `--posix` with `ENV` keeps the login shell.

## Consequences

- The user's own startup files run as they do without Ruta, a login shell included. Ruta's files read them in the shell's own order, so a bug in that order is a bug of Ruta's. `docs/facts.md` records what each shell reads.
- Ruta's hooks run before the user's. A `.zshrc` that empties `precmd_functions`, a `PROMPT_COMMAND` that sets `PS0` anew in bash 4.4 and later, or a `.bashrc` that sets the `DEBUG` trap later in an older bash, loses the marks. In bash before 4.4 a command line that is only a subshell, such as `(exit 1)`, runs without the `DEBUG` trap and prints no marks.
- macOS's own bash is bash 3.2, which in POSIX mode reads its usual files and not `ENV`. It gets no integration, so its exit status stays unknown. A bash from Homebrew gets it.
- fish 4.0 and later print the marks themselves, so Ruta's file for fish prints none there.
- A shell inside ssh that prints its own marks reaches the scanner too. The ended mark's rules decide which marks count (`docs/design.md`, Titles and marks).
