//! A place in a file: the line and the column that a path link names after its path, or the
//! line of a match of the search in files. This module is in the pure core. The links, the
//! search in files, the preview and the editor command all read it.

/// A place in a file, as in `src/grid.rs:42:7`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Position {
    /// The line, counted from 1.
    pub(crate) line: u32,
    /// The column, counted from 1, when the link names one.
    pub(crate) column: Option<u32>,
}
