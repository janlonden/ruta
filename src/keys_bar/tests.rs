use super::*;

fn labels(keys: &[BarKey]) -> Vec<String> {
    keys.iter()
        .map(|key| {
            let caps: Vec<&str> = key.keys.iter().map(KeyLabel::as_str).collect();
            format!("{} {}", key.label, caps.join(" "))
        })
        .collect()
}

#[test]
fn the_bar_shows_a_rebound_key_as_bound_and_leaves_out_an_unbound_command() {
    let config = Config::parse(
        "[keys]\nfind-file = \"cmd-shift-o\"\nminimize-terminal = \"\"\n",
        Platform::MacOs,
    )
    .unwrap();
    assert_eq!(
        labels(&bar_keys(&config, Platform::MacOs)),
        [
            "Palette ⇧⌘P",
            "Files ⇧⌘O",
            "Search ⇧⌘F",
            "New ⌘T",
            "Split ⌘D",
            "Focus ⌥⌘←↓↑→",
            "Settings ⌘,",
        ]
    );
}

const CMD: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: true,
};

const CMD_SHIFT: Modifiers = Modifiers { shift: true, ..CMD };

/// What the bar does at each step, from `Hidden` on macOS.
enum Step {
    Held(Modifiers),
    Input(Input),
    Hold,
}

/// The bar after `steps`, from `Hidden` on macOS.
fn after(steps: &[Step]) -> KeysBar {
    steps.iter().fold(KeysBar::Hidden, |bar, step| match *step {
        Step::Held(held) => bar.after_modifiers(held, Platform::MacOs),
        Step::Input(input) => bar.after_input(input),
        Step::Hold => bar.after_hold(),
    })
}

#[test]
fn a_key_or_a_press_with_cmd_keeps_the_bar_hidden_until_cmd_is_pressed_again() {
    let key_with_shift = [
        Step::Held(CMD),
        Step::Held(CMD_SHIFT),
        Step::Input(Input::KeyOrPress(CMD_SHIFT)),
        Step::Held(CMD),
        Step::Hold,
    ];
    assert!(
        !after(&key_with_shift).is_shown(),
        "after ⌘⇧P and ⇧ released"
    );
    let press_while_shown = [
        Step::Held(CMD),
        Step::Hold,
        Step::Input(Input::KeyOrPress(CMD)),
        Step::Held(CMD_SHIFT),
        Step::Held(CMD),
        Step::Hold,
    ];
    assert!(
        !after(&press_while_shown).is_shown(),
        "after ⌘click and ⇧ tapped"
    );
    let cmd_again = [
        Step::Held(CMD),
        Step::Input(Input::KeyOrPress(CMD)),
        Step::Held(Modifiers::default()),
        Step::Held(CMD),
        Step::Hold,
    ];
    assert_eq!(after(&cmd_again), KeysBar::Held, "after ⌘ pressed again");
}
