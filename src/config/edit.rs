//! One setting written into the text of the config file, with the rest of the text as the
//! user left it: comments, blank lines and the order of the keys. This module is in the pure
//! core, and `config/file.rs` in the edge reads and writes the file.

use std::fmt;

use toml_edit::{DocumentMut, Item, TableLike, Value};

/// Why the text can't take the setting, so the file stays as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// The text isn't valid TOML.
    NotToml,
    /// A part of the key, such as `font` of `font.size`, names a value that isn't a table.
    NotTable(String),
    /// The key names a table, which a value would replace.
    Table(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NotToml => write!(f, "the file isn't valid TOML"),
            Problem::NotTable(name) => write!(f, "{name} isn't a table"),
            Problem::Table(name) => write!(f, "{name} is a table"),
        }
    }
}

impl std::error::Error for Problem {}

/// The config file's `text` with the dotted `key`, such as `font.size`, set to `value`. `None`
/// for `text` is a missing file.
///
/// # Errors
///
/// Returns the problem when the text can't take the setting.
pub(crate) fn set(text: Option<&str>, key: &str, value: Value) -> Result<String, Problem> {
    let mut document: DocumentMut = text
        .unwrap_or_default()
        .parse()
        .map_err(|_| Problem::NotToml)?;
    let new_table = key
        .split_once('.')
        .map(|(first, _)| first)
        .filter(|first| !document.contains_key(first));
    // Each dotted path before the last part, such as `colors` and `colors.light` of
    // `colors.light.red`, names a table.
    let table = key
        .match_indices('.')
        .map(|(end, _)| &key[..end])
        .try_fold(
            document.as_table_mut() as &mut dyn TableLike,
            |table, path| {
                table
                    .entry(last_part(path))
                    .or_insert(toml_edit::table())
                    .as_table_like_mut()
                    .ok_or_else(|| Problem::NotTable(path.to_string()))
            },
        )?;
    let name = last_part(key);
    match table.get_mut(name) {
        None => {
            table.insert(name, Item::Value(value));
        }
        Some(Item::Value(old)) => {
            // The old value's decor holds the spaces and the comment after it on its line.
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        Some(Item::Table(_) | Item::ArrayOfTables(_)) => {
            return Err(Problem::Table(key.to_string()));
        }
        // `toml_edit` uses `Item::None` for a key it took out, and the parse never gives one.
        Some(item @ Item::None) => *item = Item::Value(value),
    }
    if let Some(name) = new_table {
        below_the_end(&mut document, name);
    }
    Ok(document.to_string())
}

/// Moves the comments and blank lines at the end of `document` above the new table `name`,
/// which `toml_edit` would put above them, so the table goes at the end of the file.
fn below_the_end(document: &mut DocumentMut, name: &str) {
    let end = document.trailing().as_str().unwrap_or_default().to_string();
    if end.trim().is_empty() {
        return;
    }
    let Some(table) = document.get_mut(name).and_then(Item::as_table_mut) else {
        return;
    };
    table.decor_mut().set_prefix(format!("{end}\n"));
    document.set_trailing("");
}

/// The part of the dotted `key` after its last dot.
fn last_part(key: &str) -> &str {
    key.rsplit_once('.').map_or(key, |(_, part)| part)
}

#[cfg(test)]
mod tests;
