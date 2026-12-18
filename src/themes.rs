//! The themes: Ruta's own, the built-in ones and the user's theme files, and the lookup of a
//! theme by its name. This module is in the pure core. A theme is the colors of one appearance
//! under a name, and a name may have a theme for light, one for dark, or both. Each built-in
//! theme file in `themes/` holds the license of its colors.

use std::sync::LazyLock;

use alacritty_terminal::vte::ansi::Rgb;
use serde::Deserialize;

use crate::colors::{Theme, rgb};
use crate::config::{Problem, toml_problem};

/// The name of Ruta's own theme, the default for light and for dark.
pub(crate) const RUTA: &str = "Ruta";

/// The built-in theme files other than Ruta's own, with their names.
const BUILT_IN_FILES: [(&str, &str); 7] = [
    ("Catppuccin", include_str!("themes/catppuccin.toml")),
    ("Dracula", include_str!("themes/dracula.toml")),
    ("Gruvbox", include_str!("themes/gruvbox.toml")),
    ("Nord", include_str!("themes/nord.toml")),
    ("Rosé Pine", include_str!("themes/rose_pine.toml")),
    ("Solarized", include_str!("themes/solarized.toml")),
    ("Tokyo Night", include_str!("themes/tokyo_night.toml")),
];

/// Ruta's own theme and the built-in theme files, read once.
static BUILT_IN: LazyLock<Vec<ThemeFile>> = LazyLock::new(|| {
    let ruta = ThemeFile {
        name: RUTA.into(),
        light: Some(Theme::light()),
        dark: Some(Theme::dark()),
    };
    let files = BUILT_IN_FILES.iter().map(|(name, text)| {
        // The files are compiled in, and `every_built_in_theme_sets_every_color` parses each
        // one without a problem.
        ThemeFile::parse(name, text)
            .expect("a built-in theme file has no problem, as its test checks")
    });
    std::iter::once(ruta).chain(files).collect()
});

/// Light or dark, the two appearances that each have a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    /// The other appearance.
    #[must_use]
    pub(crate) fn other(self) -> Appearance {
        match self {
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::Light,
        }
    }

    /// The appearance as the config file's keys write it, as in `theme.light`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    /// The key of the config file that names the theme for the appearance.
    pub(crate) fn theme_key(self) -> &'static str {
        match self {
            Appearance::Light => "theme.light",
            Appearance::Dark => "theme.dark",
        }
    }
}

/// Which appearance shows, from `theme-mode` in the config file: the system's, or light or
/// dark whatever the system shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// Every mode, in the order of the segments of its row in the scope Settings and of Enter on it.
    pub(crate) const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    /// The mode that the config file writes as `name`.
    pub(crate) fn from_name(name: &str) -> Option<ThemeMode> {
        ThemeMode::ALL.into_iter().find(|mode| mode.name() == name)
    }

    /// The appearance that forces the opposite of `shown`, which "Switch light and dark"
    /// writes.
    pub(crate) fn opposite_of(shown: Appearance) -> ThemeMode {
        match shown {
            Appearance::Light => ThemeMode::Dark,
            Appearance::Dark => ThemeMode::Light,
        }
    }

    /// The forced appearance, or `None` when the system's shows.
    pub(crate) fn forced(self) -> Option<Appearance> {
        match self {
            ThemeMode::System => None,
            ThemeMode::Light => Some(Appearance::Light),
            ThemeMode::Dark => Some(Appearance::Dark),
        }
    }

    /// The appearance that shows while the system shows `system`.
    pub(crate) fn appearance(self, system: Appearance) -> Appearance {
        self.forced().unwrap_or(system)
    }

    /// The value as the config file writes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }
}

/// The themes of one name, from a theme file or built into Ruta.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThemeFile {
    /// The name, which a theme file of the user takes from its file name without `.toml`.
    pub(crate) name: String,
    /// The theme for light, if the file has one.
    pub(crate) light: Option<Theme>,
    /// The theme for dark, if the file has one.
    pub(crate) dark: Option<Theme>,
}

impl ThemeFile {
    /// The themes in `text`, the theme file named `name`. A color that the file leaves out is
    /// the color of Ruta's own theme.
    ///
    /// # Errors
    ///
    /// Returns every problem in the text: TOML that doesn't parse, and keys or colors that the
    /// app refuses. Each line starts with the file's name, and no problem has a key, because
    /// the key is not one of the config file.
    pub(crate) fn parse(name: &str, text: &str) -> Result<ThemeFile, Vec<Problem>> {
        ThemeFile::parse_over(name, text, &Theme::light(), &Theme::dark())
    }

    /// The themes in `text` on top of `light` and `dark`.
    fn parse_over(
        name: &str,
        text: &str,
        light: &Theme,
        dark: &Theme,
    ) -> Result<ThemeFile, Vec<Problem>> {
        let path = format!("themes/{name}.toml");
        let in_file = |text: &str| Problem::of_file(format!("{path}: {text}"));
        let table: ColorsTable =
            toml::from_str(text).map_err(|error| vec![in_file(&toml_problem(text, &error))])?;
        let (light, dark, problems) = table.apply("", light, dark);
        if !problems.is_empty() {
            return Err(problems
                .iter()
                .map(|problem| in_file(&problem.text))
                .collect());
        }
        Ok(ThemeFile {
            name: name.into(),
            light,
            dark,
        })
    }

    /// The theme for `appearance`, if the file has one.
    fn theme(&self, appearance: Appearance) -> Option<&Theme> {
        match appearance {
            Appearance::Light => self.light.as_ref(),
            Appearance::Dark => self.dark.as_ref(),
        }
    }
}

/// The theme named `name` for `appearance`. A theme in `user`, the user's theme files, wins
/// over a built-in theme of the same name.
pub(crate) fn find(name: &str, appearance: Appearance, user: &[ThemeFile]) -> Option<Theme> {
    user.iter()
        .chain(BUILT_IN.iter())
        .filter(|file| file.name == name)
        .find_map(|file| file.theme(appearance))
        .cloned()
}

/// Whether `user`, the user's theme files, has a theme named `name` for `appearance`.
pub(crate) fn is_own(name: &str, appearance: Appearance, user: &[ThemeFile]) -> bool {
    user.iter()
        .any(|file| file.name == name && file.theme(appearance).is_some())
}

/// The names of the themes for `appearance`: Ruta's own, the other built-in themes, and then
/// the rest of `user`, the user's theme files, in their order. Each name shows once.
pub(crate) fn names(appearance: Appearance, user: &[ThemeFile]) -> Vec<&str> {
    let has = |file: &&ThemeFile| file.theme(appearance).is_some();
    let built_in: Vec<&str> = BUILT_IN
        .iter()
        .filter(has)
        .map(|file| file.name.as_str())
        .collect();
    let own = user
        .iter()
        .filter(has)
        .map(|file| file.name.as_str())
        .filter(|name| !built_in.contains(name));
    built_in.iter().copied().chain(own).collect()
}

/// The keys of the `[colors]` table of the config file, which a theme file holds too: a table
/// of colors for light and one for dark.
#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColorsTable {
    light: Option<ColorTable>,
    dark: Option<ColorTable>,
}

impl ColorsTable {
    /// The colors of the table for light on top of `light`, and of the table for dark on top of
    /// `dark`, or `None` for a table that is left out, and the problems with the colors that
    /// it refuses. `prefix` comes before `light` and `dark` in the key of a problem.
    pub(crate) fn apply(
        self,
        prefix: &str,
        light: &Theme,
        dark: &Theme,
    ) -> (Option<Theme>, Option<Theme>, Vec<Problem>) {
        let (light, mut problems) = self.light.map_or((None, Vec::new()), |table| {
            let (theme, problems) = table.apply(&format!("{prefix}light"), light);
            (Some(theme), problems)
        });
        let dark = self.dark.map(|table| {
            let (theme, found) = table.apply(&format!("{prefix}dark"), dark);
            problems.extend(found);
            theme
        });
        (light, dark, problems)
    }

    /// `theme` with the colors of the table for `appearance` on top. The config check has
    /// reported the colors that the table refuses, and each keeps its value in `theme`.
    #[must_use]
    pub(crate) fn over(&self, appearance: Appearance, theme: Theme) -> Theme {
        let table = match appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        };
        match table {
            Some(table) => table.clone().apply("", &theme).0,
            None => theme,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ColorTable {
    window_background: Option<String>,
    unfocused_terminal_background: Option<String>,
    terminal_background: Option<String>,
    box_background: Option<String>,
    foreground: Option<String>,
    dim: Option<String>,
    accent: Option<String>,
    cursor: Option<String>,
    ansi: Option<Vec<String>>,
}

impl ColorTable {
    /// `theme` with the colors of this table, and the problems with the colors that it
    /// refuses. A refused color keeps its value in `theme`.
    fn apply(self, table: &str, theme: &Theme) -> (Theme, Vec<Problem>) {
        let mut problems = Vec::new();
        let mut color = |name: &str, value: Option<&str>, old: Rgb| {
            let Some(value) = value else {
                return old;
            };
            parse_color(value).unwrap_or_else(|| {
                let key = format!("{table}.{name}");
                let text = format!("{key}: {value} is not a color like #4271ae");
                problems.push(Problem::of_key(key, text));
                old
            })
        };
        let ansi = self.ansi.as_deref();
        let ansi_length = ansi.filter(|ansi| ansi.len() != 16).map(|ansi| {
            let key = format!("{table}.ansi");
            let text = format!("{key} must have 16 colors, not {}", ansi.len());
            Problem::of_key(key, text)
        });
        let theme = Theme {
            window_background: color(
                "window-background",
                self.window_background.as_deref(),
                theme.window_background,
            ),
            unfocused_terminal_background: color(
                "unfocused-terminal-background",
                self.unfocused_terminal_background.as_deref(),
                theme.unfocused_terminal_background,
            ),
            terminal_background: color(
                "terminal-background",
                self.terminal_background.as_deref(),
                theme.terminal_background,
            ),
            box_background: color(
                "box-background",
                self.box_background.as_deref(),
                theme.box_background,
            ),
            foreground: color("foreground", self.foreground.as_deref(), theme.foreground),
            dim: color("dim", self.dim.as_deref(), theme.dim),
            accent: color("accent", self.accent.as_deref(), theme.accent),
            cursor: color("cursor", self.cursor.as_deref(), theme.cursor),
            ansi: match ansi.filter(|ansi| ansi.len() == 16) {
                Some(ansi) => std::array::from_fn(|i| {
                    color(&format!("ansi[{i}]"), Some(&ansi[i]), theme.ansi[i])
                }),
                None => theme.ansi,
            },
        };
        problems.extend(ansi_length);
        (theme, problems)
    }
}

/// The color in `value`, or `None` when it isn't written as `#rrggbb`.
fn parse_color(value: &str) -> Option<Rgb> {
    value
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map(rgb)
}

#[cfg(test)]
mod tests;
