//! The lists of "Choose theme", from `docs/design.md`, section "Choose theme": one list of
//! themes per appearance, the query, and the theme selected in each. This module is in the
//! pure core. The selected theme of the list that shows is the one the window shows, and Enter
//! keeps the selected theme of each appearance.

use std::ops::Range;
use std::sync::Arc;

use alacritty_terminal::vte::ansi::Rgb;

use crate::colors::Theme;
use crate::config::Config;
use crate::list::{List, Query, Scroll, Selection};
use crate::themes::Appearance;

/// One theme in a list. The view draws its name and note on every frame, so they are in an
/// `Arc` that it takes without a copy.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// The name, as `theme.light` and `theme.dark` write it.
    pub(crate) name: Arc<str>,
    /// The dim text at the right of the row: the user's theme file and "in use".
    pub(crate) note: Option<Arc<str>>,
    /// The colors that the row's swatch shows, or `None` for a theme that the config file
    /// can't read.
    pub(crate) swatch: Option<Swatch>,
    /// Whether the config file names the theme for its appearance.
    in_use: bool,
}

/// The colors of a theme that its row shows as a small swatch, in the order the swatch shows
/// them (`docs/design.md`, Choose theme).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Swatch {
    pub(crate) window: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) text: Rgb,
}

impl Swatch {
    fn of(theme: &Theme) -> Swatch {
        Swatch {
            window: theme.window_background,
            accent: theme.accent,
            text: theme.foreground,
        }
    }
}

impl Entry {
    fn new(name: &str, theme: Option<&Theme>, is_own: bool, in_use: bool) -> Entry {
        let file = is_own.then(|| format!("{name}.toml"));
        let parts: Vec<&str> = file
            .as_deref()
            .into_iter()
            .chain(in_use.then_some("in use"))
            .collect();
        Entry {
            name: name.into(),
            note: (!parts.is_empty()).then(|| parts.join(" · ").into()),
            swatch: theme.map(Swatch::of),
            in_use,
        }
    }
}

/// The list of one appearance and the name selected in it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Themes {
    entries: Vec<Entry>,
    selected: String,
}

impl Themes {
    fn new(config: &Config, appearance: Appearance) -> Themes {
        let in_use = config.theme_name(appearance);
        let entries = config
            .theme_names(appearance)
            .into_iter()
            .map(|name| {
                Entry::new(
                    name,
                    config.theme(name, appearance).as_ref(),
                    config.is_own_theme(name, appearance),
                    name == in_use,
                )
            })
            .collect();
        Themes {
            entries,
            selected: in_use.to_string(),
        }
    }

    /// The name in use, which Enter changes only when another is selected.
    fn in_use(&self) -> Option<&str> {
        self.entries
            .iter()
            .find(|entry| entry.in_use)
            .map(|entry| &*entry.name)
    }
}

/// What Enter keeps: each appearance whose selected theme is not the one in use, with the
/// selected name. The appearance that the window shows comes first.
pub(crate) type Kept = Vec<(Appearance, String)>;

/// The theme in `kept` that the window shows once the picker closes: the one of
/// `window_appearance`, the window's own appearance without a theme on trial. It stays on trial
/// until the config file that names it is read.
pub(crate) fn shown_after(
    kept: &Kept,
    window_appearance: Appearance,
) -> Option<(Appearance, &str)> {
    kept.iter()
        .find(|(appearance, _)| *appearance == window_appearance)
        .map(|(appearance, name)| (*appearance, name.as_str()))
}

/// The two lists, the one that shows, its query and its selection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThemePicker {
    /// The window's own appearance without a theme on trial, which it shows again when the
    /// picker closes.
    window_appearance: Appearance,
    appearance: Appearance,
    light: Themes,
    dark: Themes,
    query: String,
    /// An index into `matches()`, and the rows that show.
    selection: Selection,
}

/// An empty picker, which only holds a view's place while a method takes its picker by value.
impl Default for ThemePicker {
    fn default() -> ThemePicker {
        ThemePicker {
            window_appearance: Appearance::Light,
            appearance: Appearance::Light,
            light: Themes::default(),
            dark: Themes::default(),
            query: String::new(),
            selection: Selection::default(),
        }
    }
}

impl ThemePicker {
    /// The lists of the themes in `config`, showing the list of `appearance` with the theme in
    /// use selected, in a window that shows `window_appearance`.
    pub(crate) fn new(
        config: &Config,
        appearance: Appearance,
        window_appearance: Appearance,
    ) -> ThemePicker {
        ThemePicker {
            window_appearance,
            appearance: Appearance::Light,
            light: Themes::new(config, Appearance::Light),
            dark: Themes::new(config, Appearance::Dark),
            query: String::new(),
            selection: Selection::default(),
        }
        .with_appearance(appearance)
    }

    /// The appearance whose list shows.
    pub(crate) fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// The window's own appearance without a theme on trial.
    pub(crate) fn window_appearance(&self) -> Appearance {
        self.window_appearance
    }

    /// The text of the query field.
    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    fn themes(&self, appearance: Appearance) -> &Themes {
        match appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        }
    }

    /// The picker with `change` made to the list of the appearance that shows.
    fn change_shown(self, change: impl FnOnce(Themes) -> Themes) -> ThemePicker {
        match self.appearance {
            Appearance::Light => ThemePicker {
                light: change(self.light),
                ..self
            },
            Appearance::Dark => ThemePicker {
                dark: change(self.dark),
                ..self
            },
        }
    }

    /// The themes of the list that shows whose name contains every word of the query,
    /// ignoring case.
    pub(crate) fn matches(&self) -> Vec<&Entry> {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.themes(self.appearance)
            .entries
            .iter()
            .filter(|entry| {
                let name = entry.name.to_lowercase();
                words.iter().all(|word| name.contains(word))
            })
            .collect()
    }

    /// The position of the selected theme in `matches()`.
    pub(crate) fn selected_index(&self) -> usize {
        self.selection.index()
    }

    /// The appearance whose list shows and the name selected in it, which every window shows
    /// on trial.
    pub(crate) fn on_trial(&self) -> (Appearance, &str) {
        (self.appearance, &self.themes(self.appearance).selected)
    }

    /// The picker with the list of `appearance` showing, an empty query, and the theme
    /// selected in that list before.
    #[must_use]
    pub(crate) fn with_appearance(self, appearance: Appearance) -> ThemePicker {
        let picker = ThemePicker {
            appearance,
            query: String::new(),
            ..self
        };
        let matches = picker.matches();
        let selected = &picker.themes(appearance).selected;
        let index = matches
            .iter()
            .position(|entry| *entry.name == **selected)
            .unwrap_or_default();
        let selection = picker.selection.cleared().relocated(index, matches.len());
        ThemePicker {
            selection,
            ..picker
        }
    }

    /// The picker in a box with room for `rows` rows. A selected row that showed stays in view.
    #[must_use]
    pub(crate) fn fitting(self, rows: usize) -> ThemePicker {
        let selection = self.selection.fitting(rows, self.matches().len());
        ThemePicker { selection, ..self }
    }

    /// The most rows that show in the box.
    pub(crate) fn room(&self) -> usize {
        self.selection.room()
    }

    /// The picker with the theme at `index` of `matches()` selected, as a click on its row
    /// selects it.
    #[must_use]
    pub(crate) fn select(self, index: usize) -> ThemePicker {
        let count = self.matches().len();
        let selection = self
            .selection
            .relocated(index.min(count.saturating_sub(1)), count);
        ThemePicker { selection, ..self }.with_selected_name()
    }

    /// The picker whose list that shows records the name at the selection. A query that
    /// matches no theme selects the theme in use again, so the windows show no theme that no
    /// row shows (`docs/design.md`, "Choose theme").
    fn with_selected_name(self) -> ThemePicker {
        let name = self
            .matches()
            .get(self.selection.index())
            .map(|entry| entry.name.to_string());
        self.change_shown(|themes| {
            let selected = name
                .or_else(|| themes.in_use().map(str::to_string))
                .unwrap_or(themes.selected);
            Themes { selected, ..themes }
        })
    }
}

impl List for ThemePicker {
    type Choice = Kept;

    fn select_next(self) -> ThemePicker {
        let selection = self.selection.next(self.matches().len());
        ThemePicker { selection, ..self }.with_selected_name()
    }

    fn select_previous(self) -> ThemePicker {
        let selection = self.selection.previous(self.matches().len());
        ThemePicker { selection, ..self }.with_selected_name()
    }

    /// Enter does nothing while the query matches no theme, as in the palette.
    fn chosen(&self) -> Option<Kept> {
        if self.matches().is_empty() {
            return None;
        }
        let first = self.window_appearance;
        let kept = [first, first.other()]
            .into_iter()
            .filter_map(|appearance| {
                let themes = self.themes(appearance);
                (themes.in_use() != Some(themes.selected.as_str()))
                    .then(|| (appearance, themes.selected.clone()))
            })
            .collect();
        Some(kept)
    }
}

impl Query for ThemePicker {
    fn with_query(self, query: &str) -> ThemePicker {
        let mut text = self.query;
        text.clear();
        text.push_str(query);
        ThemePicker {
            query: text,
            selection: self.selection.cleared(),
            ..self
        }
        .with_selected_name()
    }
}

impl Scroll for ThemePicker {
    fn shown(&self) -> Range<usize> {
        self.selection.shown(self.matches().len())
    }

    fn scrolled(self, rows: f32) -> ThemePicker {
        let selection = self.selection.scrolled(rows, self.matches().len());
        ThemePicker { selection, ..self }
    }
}

#[cfg(test)]
mod tests;
