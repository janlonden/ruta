//! The scope Settings of the command palette: the rows of the settings that the palette
//! shows and what a key, a click or the keyboard leaving a row's field does to them. This
//! module is in the pure core. `settings_scope` decides what the settings answer, and the
//! palette moves its own selection with them.

use std::ops::Range;

use super::{Palette, Row, selected_at};
use crate::config::Config;
use crate::list::{Key, List};
use crate::settings_scope::{self, Answer, Defaults, Drawn, Input, SettingsScope};

impl Palette {
    /// The palette with `settings` as the rows of the settings, filtered by its query, and the
    /// first entry selected.
    #[must_use]
    pub(crate) fn with_settings(self, settings: SettingsScope) -> Palette {
        let settings = settings.with_query(&self.query);
        Palette { settings, ..self }.at_first_entry()
    }

    /// The rows of the settings, an open field and the texts it refused.
    pub(crate) fn settings(&self) -> &SettingsScope {
        &self.settings
    }

    /// The most rows of Settings, from `most` down to one, for which `fits` holds of that
    /// count and of the rows of `settings().rows()` that show in a box with room for them, as
    /// the problems under the rows that show take room from the rows.
    pub(crate) fn most_settings_rows_where(
        &self,
        most: usize,
        fits: impl Fn(usize, Range<usize>) -> bool,
    ) -> usize {
        self.selection
            .most_rows_where(most, self.settings.rows().len(), fits)
    }

    /// The selected row of the settings, or `None` when another row is selected.
    pub(crate) fn selected_setting(&self) -> Option<settings_scope::Row> {
        match self.rows().get(self.selection.index()) {
            Some(Row::Setting(row)) => Some(*row),
            Some(Row::Heading(_) | Row::Entry(_) | Row::File(_)) | None => None,
        }
    }

    /// The palette after `input` on its settings, with `typed` the text of the open field, and
    /// what the view carries out. The settings act on the palette's selected row, and an arrow
    /// key or a click moves the palette's selection, as the settings' own list would.
    #[must_use]
    pub(crate) fn answer(
        self,
        input: Input,
        typed: &str,
        config: &Config,
        defaults: &Defaults,
    ) -> (Palette, Answer) {
        let settings = match self.selected_setting() {
            Some(row) => self.settings.select(row),
            None => self.settings,
        };
        let (settings, answer) = settings.answer(input, typed, config, defaults);
        let palette = Palette { settings, ..self };
        let palette = match input {
            Input::Key(Key::Next) => palette.select_next(),
            Input::Key(Key::Previous) => palette.select_previous(),
            Input::Click(row) | Input::ClickAgain(row) => palette.with_setting_selected(row),
            Input::Part(setting, _) | Input::PartAgain(setting, _) => {
                palette.with_setting_selected(settings_scope::Row::Setting(setting))
            }
            Input::Key(Key::Confirm | Key::Dismiss) | Input::Blur => palette,
        };
        (palette, answer)
    }

    /// The palette after a press of the left button inside the open field of a row of the
    /// settings, and whether the field takes the press. `again` says that it is the second or a
    /// later press of a double or triple click.
    #[must_use]
    pub(crate) fn press_in_field(self, again: bool) -> (Palette, bool) {
        let (settings, takes) = self.settings.press_in_field(again);
        (Palette { settings, ..self }, takes)
    }

    /// The palette after a write to the config file failed.
    #[must_use]
    pub(crate) fn write_failed(self) -> Palette {
        let settings = self.settings.write_failed();
        Palette { settings, ..self }
    }

    /// The palette after the settings' values changed from `before` to `after`.
    #[must_use]
    pub(crate) fn reloaded(self, before: &[Drawn], after: &[Drawn]) -> Palette {
        let settings = self.settings.reloaded(before, after);
        Palette { settings, ..self }
    }

    /// The palette with the row of the settings `row` selected, when it shows.
    fn with_setting_selected(self, row: settings_scope::Row) -> Palette {
        let rows = self.rows();
        let Some(index) = rows.iter().position(|shown| *shown == Row::Setting(row)) else {
            return self;
        };
        let selection = selected_at(self.selection, index, &rows);
        Palette { selection, ..self }
    }
}
