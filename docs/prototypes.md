# What the prototypes settled

Jan chose the look and the layout of the first version from prototypes. `docs/design.md` holds the design as it is now and wins over this file. A later prototype is named in the section of the design that it settled.

The layout was tried in a prototype before it was chosen, and Jan picked its variant A. The prototype uses Option keys and fake terminals, and its "distribute evenly" rearranges terminals. `docs/design.md` overrides it on those points.

The look was tried in a second prototype. Jan chose its variant C on 2026-12-01. Its confirmation is a row inside the terminal, and `docs/design.md` keeps the dialog instead. macOS and Windows show the system's dialog, and Linux a box over the grid (see "Look" there). The confirmation comes from closing a terminal, closing one of several windows, "End all terminals and quit", a restart that would end the terminals, and a launch that finds a shell host of another version. Only the first of them has a terminal to put a row in. The last two ask "Restarting ends N terminals." with "Restart" and "Cancel".

The key labels were tried in a third prototype. Jan chose its "two tone" style on 2026-12-01. The prototype draws it in the system font at 14 pixels, and the app draws it in its own font at the font size.

The look without hairlines was tried in a fourth prototype. Jan chose its variant AB on 2026-12-01: no hairlines, a background on every terminal, and faded text in the terminals without the focus. Jan dropped the faded text later the same day, so a terminal without the focus draws its text like the focused one.

The app icon was tried in a fifth prototype, over eight rounds. Jan chose T2 of round 7 on 2026-12-01, without color: a square on its corner, with a prompt sign and a dash inside it.

The preview was tried in a sixth prototype, over four rounds. Jan chose its variant C, the sheet, on 2026-12-02. The prototype is the branch `prototype/preview`, which never merges.

The restored terminal was tried in a prototype of three variants. Jan chose its variant A, a line of words, on 2026-12-07: the saved text keeps its colors, and one dim line under it says when it was saved. The prototype is the branch `prototype/restored-terminal`, which never merges.
