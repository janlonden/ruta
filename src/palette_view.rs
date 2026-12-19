//! The command palette under the Toolbar. This module is in the shell. The view shows the field,
//! the row of scopes, the rows and the footer, takes the keys, and emits the entry that runs,
//! which the window carries out after it closes the palette, or the file that the Preview
//! opens. Its child `settings_rows` draws the rows of the settings and carries out what the
//! settings answer.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Div, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    Render, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};

use crate::actions::{NextScope, PALETTE_CONTEXT, PreviousScope};
use crate::colors::Theme;
use crate::command::{Command, Platform};
use crate::git::Location;
use crate::list::{Fit, Key, Scroll, shown_rows};
use crate::list_view::{
    ListEmitter, QueryField, chosen_on_click, with_fill, with_list_keys, with_wheel,
};
use crate::look::parts::{controls, icon};
use crate::look::{
    self, BOX_SPACING, CapsOn, GAP, GROUP_HEADING_WEIGHT, Icon, LIST_PADDING, PADDING,
    PALETTE_FOOTER_HEIGHT, PALETTE_PART_GAP, PALETTE_ROW_HEIGHT, PALETTE_ROW_PADDING, SHEET_MARGIN,
};
use crate::over_grid::Opener;
use crate::palette::{Choice, Entry, Palette, Row, Scope, Target};
use crate::position::Position;
use crate::settings::{Settings, WriteProblem};
use crate::settings_scope::{Defaults, Drawn, Input};
use crate::themes::Appearance;
use crate::{settings, text_field};

mod files;
mod settings_rows;

use files::Searches;
use settings_rows::Field;

/// What the command palette asks of the window.
pub(crate) enum PaletteEvent {
    Run(Target),
    /// "Choose theme" opens on the list of the appearance in the palette's place, from a row
    /// of the settings.
    ChooseTheme(Appearance),
    /// Opens the file at this absolute path in the Preview, at this place.
    Open {
        path: PathBuf,
        at: Option<Position>,
        opener: Opener,
    },
    Dismiss,
}

/// The command palette under the Toolbar, with the reading of the files and the search in
/// files behind its scopes Files and In files.
pub(crate) struct PaletteView {
    palette: Palette,
    query: QueryField,
    searches: Searches,
    /// The shell and the editor that apply when the config file names none.
    defaults: Defaults,
    /// The text field of the row of the settings that is edited, which has the keyboard.
    field: Option<Field>,
    /// The value of each setting and the config check's problem with its key, made when the
    /// palette opens and again when the settings change, so a frame draws them without making
    /// them.
    drawn: Vec<Drawn>,
    _settings: Subscription,
    /// A failed write ends the steps of the stepper from the number it wrote last.
    _write_problem: Subscription,
}

impl EventEmitter<PaletteEvent> for PaletteView {}

impl PaletteView {
    /// A view of `palette`, whose query is empty. Files and In files search the files that the
    /// file tree of `location` shows, the git-ignored ones only with `show_ignored`, and say
    /// that they have no folder without a location, until `follow_location` gives one.
    /// Settings show `defaults` as the shell and the editor when the config file names none.
    pub(crate) fn new(
        palette: Palette,
        location: Option<Location>,
        show_ignored: bool,
        defaults: Defaults,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = QueryField::new(palette.scope().placeholder(), window, cx);
        let settings = cx.observe_global::<Settings>(|view: &mut Self, cx| {
            view.redraw(cx);
        });
        let write_problem = cx.observe_global::<WriteProblem>(|view: &mut Self, cx| {
            if settings::write_problem(cx).is_some() {
                view.palette = std::mem::take(&mut view.palette).write_failed();
            }
        });
        let palette = if location.is_some() {
            palette
        } else {
            palette.without_folder()
        };
        let mut view = PaletteView {
            palette,
            query,
            searches: Searches::new(location, show_ignored),
            defaults,
            field: None,
            drawn: Vec::new(),
            _settings: settings,
            _write_problem: write_problem,
        };
        view.redraw(cx);
        view.follow_scope(cx);
        view
    }

    /// The palette's scope, query, rows and selection.
    #[cfg(all(test, unix))]
    pub(crate) fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The query field.
    #[cfg(all(test, unix))]
    pub(crate) fn query(&self) -> &QueryField {
        &self.query
    }

    /// Shows the scope that `change` gives the palette, with the query it has.
    fn change_scope(
        &mut self,
        change: impl FnOnce(Palette) -> Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_open_field(window, cx);
        self.palette = change(std::mem::take(&mut self.palette));
        let placeholder = self.palette.scope().placeholder();
        self.query.set_placeholder(placeholder, window, cx);
        self.follow_scope(cx);
        cx.notify();
    }

    /// The query field, with the count of In files at its right end.
    fn render_field(&self, theme: &Theme, window: &Window, cx: &mut App) -> Div {
        let count = self.palette.count().map(|count| {
            div()
                .debug_selector(|| "palette-count".into())
                .flex_none()
                .whitespace_nowrap()
                .text_color(look::hsla(theme.dim))
                .child(count)
                .into_any_element()
        });
        palette_field(&self.query, count, theme, window, cx)
    }

    /// The row of scopes, with the one that shows tinted. A click on a scope shows it, and the
    /// query field keeps the keyboard.
    fn render_scopes(&self, cx: &mut Context<Self>) -> Div {
        let shown = self.palette.scope();
        under_field_row().children(Scope::ALL.map(|scope| {
            controls::scope(scope.label(), scope == shown, cx)
                .debug_selector(move || format!("palette-scope-{}", scope.label()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        view.change_scope(|palette| palette.with_scope(scope), window, cx);
                    }),
                )
        }))
    }

    /// The row of `entry` at `index` of the rows: its icon or mark one inset from the box's
    /// edge, its label and dim note, and its key ending one inset from the box's edge.
    fn render_entry(
        index: usize,
        selected: bool,
        entry: &Entry,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let lead: Option<AnyElement> = match entry.mark {
            Some(mark) => Some(crate::window::render_mark(mark, theme)),
            None => icon_of(entry.target)
                .map(|shown| icon(shown, look::hsla(theme.dim), cx).into_any_element()),
        };
        let label = div().min_w_0().truncate().child(entry.label.clone());
        // A terminal's title is text that a program sets, so it keeps the one font.
        let label = if entry.mark.is_some() {
            label
        } else {
            look::label_text(label, cx)
        };
        let row = palette_row(index, lead, cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(PALETTE_PART_GAP))
                    .child(label)
                    .children(entry.note.map(|note| {
                        look::label_text(div(), cx)
                            .flex_none()
                            .text_color(look::hsla(theme.dim))
                            .child(note)
                    })),
            )
            .children(entry.key.as_ref().map(|key| {
                look::key_caps(key, CapsOn::Surface, cx)
                    .debug_selector(move || format!("palette-key-{index}"))
            }));
        chosen_on_click(
            with_fill(row, selected, theme),
            Choice::Run(entry.target),
            cx,
        )
    }

    /// The rows of All, Terminals, Commands or Settings that show: headings, entries, files and
    /// settings.
    fn render_rows(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let rows = self.palette.rows();
        let selected = self.palette.selected_index();
        shown_rows(rows.iter().copied(), self.palette.shown())
            .map(|(index, row)| match row {
                Row::Heading(group) => {
                    render_heading(index, group.heading(), theme, cx).into_any_element()
                }
                Row::Entry(entry) => Self::render_entry(index, index == selected, entry, theme, cx)
                    .into_any_element(),
                Row::File(path) => {
                    files::render_file(index, index == selected, path, theme, cx).into_any_element()
                }
                Row::Setting(row) => self
                    .render_setting(index, index == selected, row, theme, window, cx)
                    .into_any_element(),
            })
            .collect()
    }
}

/// What the keys do in every scope: the arrows select, Enter runs and Tab changes the scope.
const SCOPE_KEYS: [(&[Command], &str); 3] = [
    (
        &[Command::PaletteSelectPrevious, Command::PaletteSelectNext],
        "select",
    ),
    (&[Command::PaletteRun], "run"),
    (&[Command::PaletteNextScope], "scope"),
];

/// The box of the palette and of Themes, whose parts lie one under the other, as high as it
/// takes to show `rows` rows beside what takes `beside` of its height, and at most `box_height`.
pub(crate) fn palette_frame(rows: usize, beside: f32, window: &Window, cx: &mut App) -> Div {
    let most_height = box_height(rows, beside, window, cx);
    look::box_over_grid(cx)
        .debug_selector(|| "palette-box".into())
        .key_context(PALETTE_CONTEXT)
        .map(text_field::with_field_events)
        .w_full()
        .max_h(px(most_height))
        .flex()
        .flex_col()
        .overflow_hidden()
}

/// The query field a control high at the top of the box, with the search icon where the rows
/// have theirs, and `end` at its right end.
pub(crate) fn palette_field(
    query: &QueryField,
    end: Option<AnyElement>,
    theme: &Theme,
    window: &Window,
    cx: &mut App,
) -> Div {
    look::typing_field(cx)
        .debug_selector(|| "palette-query".into())
        .mx(px(LIST_PADDING))
        .mt(px(LIST_PADDING))
        .flex()
        .items_center()
        .gap(px(PALETTE_PART_GAP))
        .px(px(PALETTE_ROW_PADDING))
        .child(
            div()
                .debug_selector(|| "palette-query-icon".into())
                .flex_none()
                .flex()
                .child(icon(Icon::Search, look::hsla(theme.dim), cx)),
        )
        .child(
            div()
                .debug_selector(|| "query-field".into())
                .flex_1()
                .min_w_0()
                .child(query.field(window, cx)),
        )
        .children(end)
}

/// The row under the field, where the row of scopes lies, from the rows' left edge to their
/// right edge.
pub(crate) fn under_field_row() -> Div {
    div().flex_none().flex().mx(px(LIST_PADDING)).my(px(GAP))
}

/// How many rows fit in the palette's box in `window`: the box's room under the field and the
/// row of scopes, less `beside` for what the box shows beside the rows, in rows of a palette's
/// row height. A heading is lower than a row, so the rows that show fit with it too. It is none
/// where not even two rows fit with the box's bottom margin given up, so a list with headings
/// shows its entry alone (`docs/design.md`, Command palette).
fn rows_that_fit(beside: f32, window: &Window, cx: &App) -> usize {
    let row = look::scaled(PALETTE_ROW_HEIGHT, cx);
    let room = room_for_rows(beside, window, cx);
    if room + MARGIN_GIVEN_UP < 2. * row {
        return 0;
    }
    (room / row).floor().max(1.) as usize
}

/// How much lower the palette's box may reach than `palette_box_height` to show the rows that a
/// list must show: down to the spacing of a box above the window's bottom edge, from the
/// sheet's margin.
const MARGIN_GIVEN_UP: f32 = SHEET_MARGIN - BOX_SPACING;

/// The height that the palette's box in `window` has for its rows under the field and the row
/// of scopes, less `beside` for what the box shows beside the rows.
fn room_for_rows(beside: f32, window: &Window, cx: &App) -> f32 {
    let field = LIST_PADDING + look::control_height(cx);
    let under_field = GAP + controls::row_control_height(cx) + GAP;
    crate::window::palette_box_height(window, cx) - field - under_field - LIST_PADDING - beside
}

/// The most height of the palette's box in `window` that shows `rows` rows beside what takes
/// `beside` of its height. It reaches lower than `palette_box_height` when the list shows more
/// rows than fit, as a heading and one entry do in a box with room for one row, so the box
/// holds every row that shows, but never by more than `MARGIN_GIVEN_UP`. Where not even one row
/// fits, the box cuts the row at its bottom.
fn box_height(rows: usize, beside: f32, window: &Window, cx: &App) -> f32 {
    let rows_height = rows as f32 * look::scaled(PALETTE_ROW_HEIGHT, cx);
    let overflow = (rows_height - room_for_rows(beside, window, cx)).clamp(0., MARGIN_GIVEN_UP);
    crate::window::palette_box_height(window, cx) + overflow
}

/// The height of `notes` notes under or above the rows, each a row high.
pub(crate) fn notes_height(notes: usize, cx: &App) -> f32 {
    notes as f32 * look::scaled(PALETTE_ROW_HEIGHT, cx)
}

/// Fits `list` to the rows that fit in its box in `window` beside what takes `beside` of its
/// height: the footer and the notes. Settings counts the problems under its rows in
/// `settings_rows_that_fit`. The window's height and the font size change the room without a
/// change of the list, so each frame measures it, and the list changes only when the room
/// differs.
pub(crate) fn fit_to_box<L: Fit + Default>(list: &mut L, beside: f32, window: &Window, cx: &App) {
    fit_to_rows(list, rows_that_fit(beside, window, cx));
}

/// Fits `list` to a box with room for `rows` rows, when its room differs.
fn fit_to_rows<L: Fit + Default>(list: &mut L, rows: usize) {
    if rows != list.room() {
        *list = std::mem::take(list).fitting(rows);
    }
}

/// The part of the box that holds the rows and the notes, one under the other.
pub(crate) fn rows_part() -> Div {
    div()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .px(px(LIST_PADDING))
        .pb(px(LIST_PADDING))
}

/// The footer of what the keys do, which holds only the row of keys.
pub(crate) fn footer(parts: &[(&[Command], &'static str)], theme: &Theme, cx: &App) -> Div {
    div()
        .debug_selector(|| "palette-footer".into())
        .flex_none()
        .child(row_of_keys(parts, theme, cx))
}

/// The row of what the keys do, a footer high, at the bottom of every footer of the box: each
/// part shows the keys of its commands from the config file and what they do, and a part whose
/// commands have no key shows nothing.
fn row_of_keys(parts: &[(&[Command], &'static str)], theme: &Theme, cx: &App) -> Div {
    let config = settings::config(cx);
    let parts = parts.iter().filter_map(|(commands, does)| {
        let keys: Vec<Div> = commands
            .iter()
            .filter_map(|command| config.key_label(*command, Platform::current()))
            .map(|key| look::key_caps(&key, CapsOn::Surface, cx))
            .collect();
        (!keys.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(GAP))
                .children(keys)
                .child(*does)
        })
    });
    look::label_text(div(), cx)
        .debug_selector(|| "palette-keys".into())
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(BOX_SPACING))
        .h(px(footer_height(cx)))
        .px(px(PADDING))
        .text_color(look::hsla(theme.dim))
        .children(parts)
}

/// The height of the footer of what the keys do.
pub(crate) fn footer_height(cx: &App) -> f32 {
    look::scaled(PALETTE_FOOTER_HEIGHT, cx)
}

/// The row at `index` of the rows, a row high: `lead`, an icon or a mark, in its place one
/// inset from the box's edge, and the parts that the caller adds after it.
pub(crate) fn palette_row(index: usize, lead: Option<AnyElement>, cx: &App) -> Stateful<Div> {
    div()
        .id(("palette-row", index))
        .debug_selector(move || format!("palette-row-{index}"))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(PALETTE_PART_GAP))
        .h(px(look::scaled(PALETTE_ROW_HEIGHT, cx)))
        .px(px(PALETTE_ROW_PADDING))
        .child(
            div()
                .debug_selector(move || format!("palette-lead-{index}"))
                .flex_none()
                .flex()
                .justify_center()
                .w(px(look::icon_size(cx)))
                .children(lead),
        )
}

/// A group's heading at `index` of the rows: dim text at the bottom of a control of a row.
fn render_heading(index: usize, heading: &'static str, theme: &Theme, cx: &App) -> Div {
    look::label_text(div(), cx)
        .debug_selector(move || format!("palette-heading-{index}"))
        .flex_none()
        .flex()
        .items_end()
        .h(px(controls::row_control_height(cx)))
        .px(px(PALETTE_ROW_PADDING))
        .pb(px(GAP))
        .text_color(look::hsla(theme.dim))
        .font_weight(GROUP_HEADING_WEIGHT)
        .child(heading)
}

/// What the box says under the rows, such as "No command matches".
pub(crate) fn render_note(note: impl Into<SharedString>, theme: &Theme, cx: &App) -> Div {
    look::label_text(div(), cx)
        .flex()
        .items_center()
        .h(px(look::scaled(PALETTE_ROW_HEIGHT, cx)))
        .px(px(PALETTE_ROW_PADDING))
        .text_color(look::hsla(theme.dim))
        .child(note.into())
}

/// The icons of the commands that have one. A command without one shows an empty place, so
/// its label starts where the others do.
const COMMAND_ICONS: [(Command, Icon); 21] = [
    (Command::NewTerminal, Icon::Plus),
    (Command::NewTerminalInFolder, Icon::Folder),
    (Command::NewWindow, Icon::Plus),
    (Command::SplitSideBySide, Icon::Split),
    (Command::SplitOneAboveTheOther, Icon::Split),
    (Command::CloseTerminal, Icon::Close),
    (Command::MinimizeTerminal, Icon::Minus),
    (Command::ToggleSidebar, Icon::Sidebar),
    (Command::ShowFileTree, Icon::Folder),
    (Command::ShowChangesList, Icon::Branch),
    (Command::FindFile, Icon::File),
    (Command::SearchInFiles, Icon::Search),
    (Command::CopyPath, Icon::Copy),
    (Command::OpenInEditor, Icon::Open),
    (Command::OpenWithDefaultApp, Icon::Open),
    (Command::ShowInFileManager, Icon::Folder),
    (Command::Settings, Icon::Sliders),
    (Command::ChooseTheme, Icon::Sliders),
    (Command::OpenConfig, Icon::File),
    (Command::ShowPreviewBeside, Icon::Beside),
    (Command::ShowPreviewOver, Icon::Over),
];

/// The icon of an entry that runs `target`, or `None` for an entry without one.
fn icon_of(target: Target) -> Option<Icon> {
    match target {
        Target::Command(command) => COMMAND_ICONS
            .iter()
            .find(|(with_icon, _)| *with_icon == command)
            .map(|(_, shown)| *shown),
        Target::InstallUpdate | Target::Restart => Some(Icon::Get),
        Target::OpenReleaseNotes => Some(Icon::Open),
        Target::Terminal(_) | Target::TurnOnClaudeNotifications => None,
    }
}

impl ListEmitter for PaletteView {
    type List = Palette;
    type Event = PaletteEvent;

    fn list_mut(&mut self) -> &mut Palette {
        &mut self.palette
    }

    fn chosen(&self, choice: Choice) -> PaletteEvent {
        match choice {
            Choice::Run(target) => PaletteEvent::Run(target),
            Choice::File(path) => PaletteEvent::Open {
                path: self.searches.absolute(&path),
                at: None,
                opener: Opener::FileSearch,
            },
            Choice::Line(path, at) => PaletteEvent::Open {
                path: self.searches.absolute(&path),
                at: Some(at),
                opener: Opener::SearchInFiles,
            },
        }
    }

    fn dismissed(&self) -> PaletteEvent {
        PaletteEvent::Dismiss
    }

    /// The settings take a key while a row of theirs is selected or edited.
    fn carried_out(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let settings_take_it = self.palette.settings().editing().is_some()
            || self.palette.selected_setting().is_some();
        if settings_take_it {
            // The key would otherwise also reach the view under the list.
            cx.stop_propagation();
            self.answer(Input::Key(key), window, cx);
        }
        settings_take_it
    }

    /// A change of the query may start the search in files over.
    fn list_changed(&mut self, cx: &mut Context<Self>) {
        self.follow_scope(cx);
    }
}

/// The palette's keyboard is its query field.
impl Focusable for PaletteView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let notes: Vec<Div> = self
            .palette
            .notes()
            .into_iter()
            .map(|note| render_note(note, &theme, cx))
            .collect();
        // Settings explains the selected row in its footer above the row of keys, and says
        // that no setting matches above "Open the config file", which stays its last row.
        let notes_height = notes_height(notes.len(), cx);
        let (beside, footer, notes_above, notes_below) = match self.palette.scope() {
            Scope::Settings => {
                let beside = self.footer_of_settings_height(window, cx) + notes_height;
                let rows = self.settings_rows_that_fit(beside, window, cx);
                fit_to_rows(&mut self.palette, rows);
                (
                    beside + self.problems_height(self.palette.shown(), window, cx),
                    self.render_footer_of_settings(&theme, window, cx),
                    notes,
                    Vec::new(),
                )
            }
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Files | Scope::InFiles => {
                let beside = footer_height(cx) + notes_height;
                fit_to_box(&mut self.palette, beside, window, cx);
                (beside, footer(&SCOPE_KEYS, &theme, cx), Vec::new(), notes)
            }
        };
        let shown = match self.palette.scope() {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                self.render_rows(&theme, window, cx)
            }
            Scope::Files => files::render_files(&self.palette, &theme, cx),
            Scope::InFiles => files::render_lines(&self.palette, &theme, window, cx),
        };
        palette_frame(shown.len(), beside, window, cx)
            .child(self.render_field(&theme, window, cx))
            .child(self.render_scopes(cx))
            .child(
                rows_part()
                    // Settings keeps a row under its notes, which lie above its rows, where the
                    // box has no room for its footer, which the box then cuts at its bottom.
                    .when(self.palette.scope() == Scope::Settings, |part| {
                        part.min_h(px(look::scaled(PALETTE_ROW_HEIGHT, cx)
                            + notes_height
                            + LIST_PADDING))
                    })
                    .children(notes_above)
                    .children(shown)
                    .children(notes_below),
            )
            .child(footer)
            .map(|palette| with_list_keys(palette, cx))
            .map(|palette| with_wheel(palette, PALETTE_ROW_HEIGHT, cx))
            .on_action(cx.listener(|view, _: &NextScope, window, cx| {
                view.change_scope(Palette::next_scope, window, cx);
            }))
            .on_action(cx.listener(|view, _: &PreviousScope, window, cx| {
                view.change_scope(Palette::previous_scope, window, cx);
            }))
    }
}
