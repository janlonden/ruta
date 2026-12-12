//! How Rendered Markdown splits YAML frontmatter into its keys and values, so that each value
//! shows in the column of values, also one that GPUI Kit's frontmatter plugin can't read
//! (`docs/design.md`, Look). This module is in the pure core.

/// One top-level entry of YAML frontmatter.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// The key, as written.
    pub(crate) key: String,
    /// The value's source text as written, without the indent that only places its lines
    /// under the key, such as `[one, two]` or `"Ruta: a terminal"`.
    pub(crate) value: String,
    /// The entry's lines, the key's line first, for Kit's plugin to read a plain value from.
    pub(crate) source: String,
}

/// The top-level entries of the YAML frontmatter `yaml`, in the order of the source. A line
/// that starts at the left edge with a key and a colon starts an entry, and each other line
/// belongs to the entry above it. A comment at the left edge belongs to none.
pub(crate) fn entries(yaml: &str) -> Vec<Entry> {
    let lines: Vec<&str> = yaml.lines().filter(|line| !line.starts_with('#')).collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| key_and_rest(line).map(|_| index))
        .collect();
    starts
        .iter()
        .zip(starts.iter().skip(1).copied().chain([lines.len()]))
        .filter_map(|(&start, end)| entry(&lines[start..end]))
        .collect()
}

/// The entry whose key's line is the first of `lines`.
fn entry(lines: &[&str]) -> Option<Entry> {
    let (first, rest) = lines.split_first()?;
    let (key, written) = key_and_rest(first)?;
    // The blank lines after the value are space between two entries.
    let used = rest.len() - rest.iter().rev().take_while(|line| is_blank(line)).count();
    let rest = &rest[..used];
    let indent = rest
        .iter()
        .filter(|line| !is_blank(line))
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let value = [written]
        .into_iter()
        .filter(|written| !written.is_empty())
        .chain(
            rest.iter()
                .map(|line| line.get(indent..).unwrap_or_default().trim_end()),
        )
        .collect::<Vec<_>>()
        .join("\n");
    Some(Entry {
        key: key.to_string(),
        value,
        source: [first]
            .into_iter()
            .chain(rest)
            .copied()
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

/// The key of `line` and the text after its colon, trimmed, or `None` for a line that holds
/// no key at the left edge, such as an indented line or an item of a list.
fn key_and_rest(line: &str) -> Option<(&str, &str)> {
    let is_list_item = line == "-" || ["- ", "-\t"].iter().any(|item| line.starts_with(item));
    if line.starts_with([' ', '\t']) || is_list_item {
        return None;
    }
    let (colon, _) = line.match_indices(':').find(|&(index, _)| {
        let after = &line[index + 1..];
        after.is_empty() || after.starts_with([' ', '\t'])
    })?;
    let key = line[..colon].trim_end();
    (!key.is_empty()).then(|| (key, line[colon + 1..].trim()))
}

/// Whether `line` holds only white space.
fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

#[cfg(test)]
mod tests;
