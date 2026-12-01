# Terminals live on a cell grid, not in a split tree

Each terminal covers a rectangle of whole cells on a fixed grid (24 columns by 12 rows by default). Terminals never overlap, and they grow into empty cells. Jan chose this on 2026-11-30 after trying three layout models in a prototype, because resizing had to snap to a grid and a terminal should be able to cover any rectangle, whatever order the terminals were opened in.

## Considered options

- **Split tree** (tmux, Zellij). It allows any arrangement, but "equal widths" depends on which split a terminal sits in, and the tree remembers the order of the splits.
- **Columns**, each a stack of terminals. It was the simplest of the three, but no terminal can span two columns.

## Consequences

- No tree records rows and columns, so "distribute evenly" has to work out from the rectangles which terminals share a row or a column.
- A resize moves a shared edge. The edge extends over every terminal that must move with it for all of them to stay rectangles.
- A hole can stay open when four terminals surround it and none can grow into it as a rectangle. The next new terminal takes it.
- Equal sizes are exact only when the number of terminals divides the number of columns or rows. Otherwise some terminals are one cell larger.
