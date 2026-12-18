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
