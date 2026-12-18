//! The settings of a running window and the command palette.

use gpui::TestAppContext;

use super::terminals::history_size;
use super::*;
use crate::command::Command;

fn grid_size(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> (u16, u16) {
    window
        .read_with(cx, |this, _| {
            let grid = this.arrangement().grid();
            (grid.columns(), grid.rows())
        })
        .unwrap()
}

#[gpui::test]
fn the_font_tries_the_fallbacks_of_the_config_file_in_order(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("fallbacks"), cx);
    let fallbacks = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            look::font(cx)
                .fallbacks
                .map(|list| list.fallback_list().to_vec())
        })
    };
    assert_eq!(fallbacks(&mut cx), None);
    change_config(
        "[font]\nfallbacks = [\"Missing Font\", \"Menlo\"]\n",
        &mut cx,
    );
    assert_eq!(
        fallbacks(&mut cx),
        Some(vec!["Missing Font".to_string(), "Menlo".to_string()])
    );
    assert_eq!(problems_of_settings(&mut cx), Vec::<String>::new());
}

fn problems_of_settings(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        settings::problems(cx)
            .iter()
            .map(|problem| problem.text.clone())
            .collect()
    })
}

#[gpui::test]
fn a_changed_key_takes_effect_without_a_restart(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("key"), cx);
    change_config("[keys]\nnew-terminal = \"cmd-y\"\n", &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    assert_eq!(rects(&window, &mut cx).len(), 1);
    cx.simulate_keystrokes(&crate::test_keys("cmd-y"));
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_changed_grid_size_scales_the_terminals_on_the_grid(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("grid"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let ids: Vec<TerminalId> = rects(&window, &mut cx).iter().map(|(id, _)| *id).collect();
    change_config("[grid]\ncolumns = 12\nrows = 6\n", &mut cx);
    assert_eq!(grid_size(&window, &mut cx), (12, 6));
    assert_eq!(
        rects(&window, &mut cx),
        vec![(ids[0], rect(0, 0, 6, 6)), (ids[1], rect(6, 0, 6, 6))]
    );
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn a_grid_size_that_the_terminals_do_not_fit_keeps_the_old_size_and_says_why(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("grid-refused"), cx);
    // Three terminals side by side need 12 columns.
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-d"));
    change_config("[grid]\ncolumns = 8\n", &mut cx);
    assert_eq!(grid_size(&window, &mut cx), (24, 12));
    assert_eq!(
        problems(&window, &mut cx),
        vec!["The terminals don't fit on a grid of 8 by 12 cells, so it stays 24 by 12."]
    );

    change_config("[grid]\ncolumns = 30\n", &mut cx);
    assert_eq!(grid_size(&window, &mut cx), (30, 12));
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn an_invalid_file_keeps_the_last_good_settings_and_shows_what_is_wrong(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("invalid"), cx);
    change_config("[grid]\ncolumns = 12\n", &mut cx);
    change_config(
        "[grid]\ncolumns = 2\n[keys]\nnew-terminal = \"cmd-y\"\n",
        &mut cx,
    );
    assert_eq!(grid_size(&window, &mut cx), (12, 12));
    assert_eq!(
        problems(&window, &mut cx),
        vec!["grid.columns must be from 4 to 200, not 2"]
    );
    cx.simulate_keystrokes(&crate::test_keys("cmd-y"));
    assert_eq!(rects(&window, &mut cx).len(), 1);

    change_config("", &mut cx);
    assert_eq!(grid_size(&window, &mut cx), (24, 12));
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn the_problems_of_the_file_say_that_the_last_good_settings_stay(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("invalid-heading"), cx);
    change_config("[grid]\ncolumns = 2\n", &mut cx);
    assert_eq!(
        problem_headings(&window, &mut cx),
        vec!["The config file has a problem, so the last good settings stay:"]
    );
}

#[gpui::test]
fn the_problems_box_has_the_same_space_around_its_text_on_every_side(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("problems-padding"), cx);
    change_config("[grid]\ncolumns = 2\n", &mut cx);
    assert_eq!(problems(&window, &mut cx).len(), 1);
    let problems = bounds("problems", &mut cx);
    let heading = bounds("problems-line-0", &mut cx);
    let last = bounds("problems-line-1", &mut cx);
    let left = heading.left() - problems.left();
    assert_eq!(heading.top() - problems.top(), left, "above the text");
    assert_eq!(
        problems.right() - heading.right(),
        left,
        "right of the text"
    );
    assert_eq!(problems.bottom() - last.bottom(), left, "under the text");
}

#[gpui::test]
fn a_changed_shell_runs_in_the_next_new_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("shell-key"), cx);
    let first = focused(&window, &mut cx);
    change_config(
        r#"shell = ["/bin/sh", "-c", "echo shell-$((6*7)); exec /bin/sh"]"#,
        &mut cx,
    );
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    assert_ne!(first, second);
    wait_for("the shell of the config file starts", &mut cx, |cx| {
        screen_text(&window, second, cx).contains("shell-42")
    });
    assert!(!screen_text(&window, first, &mut cx).contains("shell-42"));
}

#[gpui::test]
fn a_variable_of_the_env_table_reaches_the_next_new_terminal_only(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("env-table"), cx);
    let first = focused(&window, &mut cx);
    change_config("[env]\nRUTA_TEST = \"yes\"\n", &mut cx);
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    assert_ne!(first, second);
    // The typed line shows `$(printenv RUTA_TEST)` itself, so only the output has `<yes>`.
    testing::type_line_at_once("echo \"<$(printenv RUTA_TEST)>\"", &mut cx);
    wait_for("printenv prints the variable", &mut cx, |cx| {
        screen_text(&window, second, cx).contains("<yes>")
    });
    write_to_shell(
        &window,
        first,
        b"echo \"<$(printenv RUTA_TEST)>-first\"\r",
        &mut cx,
    );
    wait_for(
        "printenv prints nothing in the first terminal",
        &mut cx,
        |cx| screen_text(&window, first, cx).contains("<>-first"),
    );
}

#[gpui::test]
fn a_changed_scrollback_sets_the_scrollback_of_the_next_new_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("scrollback-key"), cx);
    let first = focused(&window, &mut cx);
    change_config("scrollback = 50\n", &mut cx);
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    // The typed command holds "200" too, so the test waits for a text that only the output has.
    let print = b"seq 1 200; echo done-$((6*7))\r";
    write_to_shell(&window, first, print, &mut cx);
    write_to_shell(&window, second, print, &mut cx);
    for id in [first, second] {
        wait_for("the shell prints 200 lines", &mut cx, |cx| {
            screen_text(&window, id, cx).contains("done-42")
        });
    }
    assert_eq!(history_size(&window, second, &mut cx), 50);
    // The first terminal opened before the change and keeps the default of 10,000 lines.
    assert!(history_size(&window, first, &mut cx) > 50);
}

#[gpui::test]
fn editing_the_file_reloads_it(cx: &mut TestAppContext) {
    let folder = testing::folder("watch");
    let path = folder.join("ruta").join("config.toml");
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();
    assert_eq!(grid_size(&window, &mut cx), (24, 12));

    std::fs::write(&path, "[grid]\ncolumns = 30\n").unwrap();
    wait_for("the new grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (30, 12)
    });

    std::fs::write(&path, "[grid]\ncolumns = x\n").unwrap();
    wait_for("the problem", &mut cx, |cx| {
        !problems(&window, cx).is_empty()
    });
    assert_eq!(grid_size(&window, &mut cx), (30, 12));
}

#[gpui::test]
fn editing_the_target_of_a_linked_config_file_reloads_it(cx: &mut TestAppContext) {
    let folder = testing::folder("watch-link");
    // A name of its own, so the reload doesn't hang on the link's name.
    testing::write(&folder, "dotfiles/ruta.toml", "");
    let target = folder.join("dotfiles").join("ruta.toml");
    let path = folder.join("ruta").join("config.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();

    std::fs::write(&target, "[grid]\ncolumns = 30\n").unwrap();
    wait_for("the new grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (30, 12)
    });

    cx.update(|_, cx| settings::write("font.size", 20, cx));
    wait_for("the new font size", &mut cx, |cx| {
        cx.update(|_, cx| settings::config(cx).font_size)
            .total_cmp(&20.)
            .is_eq()
    });
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "[grid]\ncolumns = 30\n\n[font]\nsize = 20\n"
    );
}

#[gpui::test]
fn editing_the_new_target_of_a_linked_config_file_that_was_pointed_elsewhere_reloads_it(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("watch-relink");
    testing::write(&folder, "dotfiles/ruta.toml", "");
    let path = folder.join("ruta").join("config.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(folder.join("dotfiles").join("ruta.toml"), &path).unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();

    testing::write(&folder, "other/new.toml", "[grid]\ncolumns = 30\n");
    let target = folder.join("other").join("new.toml");
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    wait_for("the new target's grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (30, 12)
    });

    // `FSEvents` can report the new link a while after the reload, and the reload of such a late
    // event would read the edit below without a watch on the new target's folder.
    std::thread::sleep(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    std::fs::write(&target, "[grid]\ncolumns = 40\n").unwrap();
    wait_for("the edited target's grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (40, 12)
    });
}

#[gpui::test]
fn editing_the_target_of_a_linked_theme_file_applies_its_colors(cx: &mut TestAppContext) {
    let folder = testing::folder("watch-theme-link");
    let red = "[light]\nterminal-background = \"#ff0000\"\n";
    testing::write(&folder, "dotfiles/paper-theme.toml", red);
    let target = folder.join("dotfiles").join("paper-theme.toml");
    let themes = folder.join("ruta").join("themes");
    std::fs::create_dir_all(&themes).unwrap();
    std::os::unix::fs::symlink(&target, themes.join("paper.toml")).unwrap();
    let path = folder.join("ruta").join("config.toml");
    std::fs::write(&path, "[theme]\nlight = \"paper\"\n").unwrap();
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    let terminal_background =
        |cx: &mut VisualTestContext| cx.update(|_, cx| look::theme(cx).terminal_background);
    wait_for("the theme of the linked theme file", &mut cx, |cx| {
        terminal_background(cx) == Rgb { r: 255, g: 0, b: 0 }
    });

    std::fs::write(&target, "[light]\nterminal-background = \"#00ff00\"\n").unwrap();
    wait_for("the edited target's theme", &mut cx, |cx| {
        terminal_background(cx) == Rgb { r: 0, g: 255, b: 0 }
    });
}

#[gpui::test]
fn editing_the_target_of_a_linked_themes_folder_applies_its_colors(cx: &mut TestAppContext) {
    let folder = testing::folder("watch-themes-link");
    let red = "[light]\nterminal-background = \"#ff0000\"\n";
    testing::write(&folder, "dotfiles/ruta-themes/paper.toml", red);
    let target = folder.join("dotfiles").join("ruta-themes");
    std::fs::create_dir_all(folder.join("ruta")).unwrap();
    std::os::unix::fs::symlink(&target, folder.join("ruta").join("themes")).unwrap();
    let path = folder.join("ruta").join("config.toml");
    std::fs::write(&path, "[theme]\nlight = \"paper\"\n").unwrap();
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    let terminal_background =
        |cx: &mut VisualTestContext| cx.update(|_, cx| look::theme(cx).terminal_background);
    wait_for("the theme of the linked themes folder", &mut cx, |cx| {
        terminal_background(cx) == Rgb { r: 255, g: 0, b: 0 }
    });

    let green = "[light]\nterminal-background = \"#00ff00\"\n";
    std::fs::write(target.join("paper.toml"), green).unwrap();
    wait_for("the edited theme file", &mut cx, |cx| {
        terminal_background(cx) == Rgb { r: 0, g: 255, b: 0 }
    });
}

// inotify needs the permission to read a folder to watch it, and `FSEvents` doesn't, so only
// Linux has a link whose target can be read and whose folder can't be watched.
#[cfg(target_os = "linux")]
#[gpui::test]
fn a_linked_config_file_whose_folder_cant_be_watched_says_why_and_the_folder_stays_watched(
    cx: &mut TestAppContext,
) {
    use std::os::unix::fs::PermissionsExt as _;

    let folder = testing::folder("watch-link-refused");
    testing::write(&folder, "dotfiles/ruta.toml", "");
    let dotfiles = folder.join("dotfiles");
    let path = folder.join("ruta").join("config.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(dotfiles.join("ruta.toml"), &path).unwrap();
    let set_mode = |mode| {
        std::fs::set_permissions(&dotfiles, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set_mode(0o100);
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    wait_for("the problem", &mut cx, |cx| {
        !problems(&window, cx).is_empty()
    });
    let lines = problems(&window, &mut cx);
    set_mode(0o755);
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].starts_with(&format!(
            "Ruta doesn't see changes of the file: {} can't be watched",
            std::fs::canonicalize(&dotfiles).unwrap().display()
        )),
        "{lines:?}"
    );

    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, "[grid]\ncolumns = 30\n").unwrap();
    wait_for("the new grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (30, 12)
    });
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn editing_a_theme_file_applies_its_colors_at_once(cx: &mut TestAppContext) {
    let folder = testing::folder("watch-theme");
    let path = folder.join("ruta").join("config.toml");
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();
    let terminal_background =
        |cx: &mut VisualTestContext| cx.update(|_, cx| look::theme(cx).terminal_background);

    // The folder of the theme files doesn't exist when the watch starts.
    testing::write(
        &folder,
        "ruta/themes/paper.toml",
        "[light]\nterminal-background = \"#ff0000\"\n",
    );
    std::fs::write(&path, "[theme]\nlight = \"paper\"\n").unwrap();
    let red = Rgb { r: 255, g: 0, b: 0 };
    wait_for("the theme of the theme file", &mut cx, |cx| {
        terminal_background(cx) == red
    });

    testing::write(
        &folder,
        "ruta/themes/paper.toml",
        "[light]\nterminal-background = \"#00ff00\"\n",
    );
    let green = Rgb { r: 0, g: 255, b: 0 };
    wait_for("the edited theme file", &mut cx, |cx| {
        terminal_background(cx) == green
    });
}

#[gpui::test]
fn opening_the_config_file_runs_the_editor_on_it_and_makes_its_folder(cx: &mut TestAppContext) {
    let scratch = testing::folder("open-config");
    let folder = scratch.join("ruta");
    let path = folder.join("config.toml");
    let (window, mut cx) = open(&scratch, cx);
    cx.update(|_, cx| settings::set_config_path(path.clone(), cx));
    let editor = "sh -c 'basename \"$1\" > opened' editor";
    apply_config_with(|config| config.editor = Some(editor.into()), &mut cx);
    assert!(!folder.exists());

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("open the config file", &mut cx);
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(folder.join("opened")).is_ok_and(|text| text == "config.toml\n")
    });
    assert_eq!(rects(&window, &mut cx).len(), 2);
    // The app makes the folder so the editor can save, and opening the file writes nothing.
    assert!(!path.exists());
}

#[gpui::test]
fn the_editor_starts_in_the_home_folder_when_the_config_folder_cant_be_made(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("open-config-blocked");
    // A file where a folder of the path should be, so the folder can't be made.
    std::fs::write(scratch.join("blocked"), "").unwrap();
    let path = scratch.join("blocked").join("ruta").join("config.toml");
    let where_file = scratch.join("where");
    let (window, mut cx) = open(&scratch, cx);
    cx.update(|_, cx| settings::set_config_path(path.clone(), cx));
    let editor = format!("sh -c 'pwd > {}' editor", where_file.display());
    apply_config_with(|config| config.editor = Some(editor), &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("open the config file", &mut cx);
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(&where_file).is_ok_and(|text| !text.is_empty())
    });
    let started = std::fs::read_to_string(&where_file).unwrap();
    assert_eq!(
        std::fs::canonicalize(started.trim()).unwrap(),
        std::fs::canonicalize(crate::window::home_folder()).unwrap()
    );
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn the_palette_lists_the_commands_that_it_can_run(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-list"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    let labels: Vec<(String, Option<String>)> = window
        .read_with(&cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .matches()
                .iter()
                .map(|entry| {
                    let key = entry.key.as_ref().map(|key| key.as_str().to_string());
                    (entry.label.clone(), key)
                })
                .collect()
        })
        .unwrap();
    // Left out: the palette itself, the nine restore commands, the sixteen commands that move
    // inside the palette, the sidebar or the preview, and "New terminal here", which the
    // sidebar's context menu offers. The window's one terminal has a row of its own.
    assert_eq!(labels.len(), Command::ALL.len() - 27 + 1);
    assert!(!labels.iter().any(|(label, _)| label == "New terminal here"));
    assert!(labels.contains(&("Increase font size".into(), Some(label("⌘=", "Ctrl+Alt+=")))));
    assert!(labels.contains(&("Decrease font size".into(), Some(label("⌘-", "Ctrl+Alt+-")))));
    assert!(labels.contains(&("Reset font size".into(), Some(label("⌘0", "Ctrl+Alt+0")))));
    assert!(labels.contains(&("New terminal".into(), Some(label("⌘T", "Ctrl+Shift+T")))));
    assert!(labels.contains(&("Rename terminal".into(), None)));
    assert!(labels.contains(&("Paste".into(), Some(label("⌘V", "Ctrl+Shift+V")))));
}

#[gpui::test]
fn the_palette_runs_a_window_command(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-window"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    assert!(palette_is_open(&window, &mut cx));
    type_line("new term", &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert_eq!(rects(&window, &mut cx).len(), 2);
    let id = focused(&window, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn new_terminal_in_folder_starts_a_terminal_in_the_folder_the_dialog_picks(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("palette-in-folder");
    let picked = testing::folder("palette-in-folder-picked");
    let (window, mut cx) = open(&folder, cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("new terminal in folder", &mut cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response({
        let picked = picked.clone();
        move |options| {
            assert!(options.directories && !options.files && !options.multiple);
            Some(vec![picked])
        }
    });
    cx.run_until_parked();
    let second = focused(&window, &mut cx);
    assert_ne!(second, first);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert!(has_keyboard(&window, second, &mut cx));
    assert_eq!(folder_of(&window, second, &mut cx), Some(picked));
}

#[gpui::test]
fn new_terminal_in_folder_opens_nothing_when_the_dialog_is_cancelled(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-in-folder-cancel"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("new terminal in folder", &mut cx);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert_eq!(rects(&window, &mut cx).len(), 1);
    assert_eq!(focused(&window, &mut cx), first);
}

#[gpui::test]
fn the_palette_runs_a_terminal_command(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-terminal"), cx);
    let id = focused(&window, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        "echo pasted-$((2+3))\n".into(),
    ));
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("paste", &mut cx);
    wait_for("the shell runs the pasted line", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("pasted-5")
    });
}

#[gpui::test]
fn the_arrow_keys_pick_an_entry_and_backspace_edits_the_query(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-arrows"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    cx.simulate_input("split sidx");
    cx.simulate_keystrokes(&crate::test_keys("backspace"));
    // "Split side by side" is the only match, so down wraps around to it.
    cx.simulate_keystrokes(&crate::test_keys("down up down enter"));
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn escape_closes_the_palette_and_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-escape"), cx);
    let id = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    assert!(!has_keyboard(&window, id, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!palette_is_open(&window, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));
    assert_eq!(rects(&window, &mut cx).len(), 1);
}

#[gpui::test]
fn about_ruta_in_the_palette_shows_the_version(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-about"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("about", &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert_eq!(cx.pending_prompt(), Some(about_dialog()));
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
}

/// Linux has no system dialog, so there Ruta draws "About Ruta" in the window, and the
/// keyboard closes it.
#[gpui::test]
fn enter_and_escape_close_about_ruta_where_ruta_draws_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("about-drawn"), cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    let id = focused(&window, &mut cx);
    let shown = |cx: &mut VisualTestContext| cx.update(|window, _| window.has_active_prompt());
    for key in ["enter", "escape"] {
        cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
        type_line("about", &mut cx);
        assert!(shown(&mut cx), "{key}");
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(!shown(&mut cx), "{key}");
        assert!(has_keyboard(&window, id, &mut cx), "{key}");
    }
}

#[gpui::test]
fn a_key_bound_in_the_config_file_shows_about_ruta(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("about-key"), cx);
    change_config("[keys]\nabout = \"cmd-j\"\n", &mut cx);
    cx.simulate_keystrokes("cmd-j");
    assert_eq!(cx.pending_prompt(), Some(about_dialog()));
}

#[gpui::test]
fn the_palette_opens_on_its_configured_key(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-key"), cx);
    change_config("[keys]\ncommand-palette = \"cmd-j\"\n", &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    assert!(!palette_is_open(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("cmd-j"));
    assert!(palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn the_keys_inside_the_palette_follow_the_config(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-inside-keys"), cx);
    change_config(
        "[keys]\npalette-select-next = \"ctrl-n\"\npalette-dismiss = \"ctrl-g\"\n",
        &mut cx,
    );
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p ctrl-n"));
    let selected = window
        .read_with(&cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().selected_index()
        })
        .unwrap();
    // From the terminal's row over the heading "Commands" to the first command.
    assert_eq!(selected, 3);
    cx.simulate_keystrokes("ctrl-g");
    assert!(!palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn the_palette_restores_a_minimized_terminal_with_the_key_of_its_position(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-restore"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let before = rects(&window, &mut cx);
    let minimized = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m cmd-shift-p"));
    let row = window
        .read_with(&cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().matches()[1].clone()
        })
        .unwrap();
    assert_eq!((row.label.as_str(), row.note), ("sh", Some("minimized")));
    assert_eq!(
        row.key.as_ref().map(crate::config::KeyLabel::as_str),
        Some(label("⌘1", "Ctrl+Alt+1").as_str())
    );

    press("down enter", &mut cx);
    assert_eq!(rects(&window, &mut cx), before);
    assert_eq!(focused(&window, &mut cx), minimized);
    assert!(has_keyboard(&window, minimized, &mut cx));
}

#[gpui::test]
fn renaming_runs_from_the_palette(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-rename"), cx);
    let id = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("rename", &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("a p i enter"));
    assert_eq!(title(&window, id, &mut cx), "api");
}

#[gpui::test]
fn a_command_bound_to_an_editing_key_wins_over_the_bytes(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("editing-key"), cx);
    let first = focused(&window, &mut cx);
    // Without echo and line editing, the terminal driver passes ^A to `cat -v` untouched.
    start_cat(&window, first, &mut cx);
    change_config("[keys]\nnew-terminal = \"cmd-left\"\n", &mut cx);

    cx.simulate_keystrokes("cmd-left");
    assert_eq!(rects(&window, &mut cx).len(), 2);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), first);
    testing::type_line_at_once("after", &mut cx);
    wait_for("cat prints the line", &mut cx, |cx| {
        screen_text(&window, first, cx).contains("after")
    });
    assert!(!screen_text(&window, first, &mut cx).contains("^Aafter"));
}

#[gpui::test]
fn every_command_with_a_key_runs_the_action_that_its_key_is_bound_to(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("actions"), cx);
    let config = Config::defaults(Platform::current());
    // The keymap, not the focused terminal, because some keys apply only in the sidebar.
    cx.update(|_, cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        for (command, _) in config.bindings() {
            let action = action(command);
            let mut bindings = keymap.bindings_for_action(action.as_ref());
            assert!(
                bindings.next().is_some(),
                "{} has no binding for its action",
                command.name()
            );
        }
    });
}

/// The screenshot window has the light theme.
mod screenshots {
    use super::*;
    use crate::colors::Theme;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    /// `HeadlessAppContext::update` leaves the effects of a change pending, and
    /// `update_window` runs them.
    fn change_config(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, text: &str) {
        cx.update_window(window.into(), |_, _, cx| {
            settings::apply(Config::parse(text, Platform::current()), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    #[test]
    fn a_changed_color_is_painted_without_a_restart() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-color"));
        // The empty bottom rows of the focused terminal.
        let before = screenshot(&mut cx, window);
        assert_eq!(count(&before, 100.0..200.0, 200.0..220.0, is(RED)), 0);

        let colors = "[colors.light]\nterminal-background = \"#ff0000\"\n";
        change_config(&mut cx, window, colors);
        let after = screenshot(&mut cx, window);
        assert!(count(&after, 100.0..200.0, 200.0..220.0, is(RED)) > 0);
    }

    #[test]
    fn a_built_in_theme_for_dark_is_painted_in_dark_mode() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-theme"));
        follow_appearance(&mut cx, window, gpui::WindowAppearance::Dark);
        // Dracula's background, in the empty bottom rows of the focused terminal.
        let dracula = Rgb {
            r: 0x28,
            g: 0x2a,
            b: 0x36,
        };
        let before = screenshot(&mut cx, window);
        assert_eq!(count(&before, 100.0..200.0, 200.0..220.0, is(dracula)), 0);

        change_config(&mut cx, window, "[theme]\ndark = \"Dracula\"\n");
        let after = screenshot(&mut cx, window);
        assert!(area_is(&after, 100.0..200.0, 200.0..220.0, dracula));
    }

    #[test]
    fn theme_mode_dark_paints_the_dark_theme_while_the_system_shows_light() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-theme-mode"));
        let dark = Theme::dark().terminal_background;
        let before = screenshot(&mut cx, window);
        assert_eq!(count(&before, 100.0..200.0, 200.0..220.0, is(dark)), 0);

        change_config(&mut cx, window, "theme-mode = \"dark\"\n");
        let after = screenshot(&mut cx, window);
        assert!(area_is(&after, 100.0..200.0, 200.0..220.0, dark));

        change_config(&mut cx, window, "theme-mode = \"system\"\n");
        let light = Theme::light().terminal_background;
        let system = screenshot(&mut cx, window);
        assert!(area_is(&system, 100.0..200.0, 200.0..220.0, light));
    }

    #[test]
    fn the_problems_of_the_file_are_painted_over_the_bottom_of_the_grid() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-problem"));
        let red = Theme::light().ansi[1];
        let before = screenshot(&mut cx, window);
        assert_eq!(count(&before, 20.0..460.0, 180.0..236.0, is(red)), 0);

        change_config(&mut cx, window, "[grid]\ncolumns = 2\n");
        let after = screenshot(&mut cx, window);
        assert!(count(&after, 20.0..460.0, 180.0..236.0, is(red)) > 0);
        assert_eq!(count(&after, 20.0..460.0, 50.0..120.0, is(red)), 0);

        change_config(&mut cx, window, "");
        let fixed = screenshot(&mut cx, window);
        assert_eq!(count(&fixed, 20.0..460.0, 180.0..236.0, is(red)), 0);
    }

    #[test]
    fn the_palette_is_painted_near_the_top_of_the_window() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-palette"));
        let background = Theme::light().terminal_background;
        // The empty rows of the focused terminal under its prompt.
        let empty = 440. * 60. * SCALE * SCALE;
        let before = screenshot(&mut cx, window);
        assert_eq!(
            count(&before, 20.0..460.0, 100.0..160.0, is(background)),
            empty as usize
        );

        dispatch(&mut cx, window, CommandPalette);
        let open = screenshot(&mut cx, window);
        // The palette's query and its entries are painted over them.
        assert!(count(&open, 20.0..460.0, 100.0..160.0, is(background)) < empty as usize);
    }

    #[test]
    fn the_palette_has_the_box_color_and_no_line_under_its_field() {
        // The window with the sidebar is wider than the palette, so the palette's edge shows.
        let (mut cx, window) = screenshot_window_with_sidebar(&testing::folder("shot-box"));
        let colors = "[colors.light]\nbox-background = \"#ff0000\"\n";
        change_config(&mut cx, window, colors);
        dispatch(&mut cx, window, CommandPalette);
        let image = screenshot(&mut cx, window);
        dump(&image, "palette");
        // The palette's box has its middle on the window's middle at x = 360. It runs from 70
        // to 650, or from 84 to 636 on macOS, 8 right of the window buttons, and its field
        // starts 4 inside it. The strip between its left edge and its field and rows, from
        // under its corner down past the field, has only the box color, so no line runs around
        // the box or under the field.
        let left = if cfg!(target_os = "macos") { 84. } else { 70. };
        assert!(area_is(&image, left + 1.0..left + 4.0, 20.0..130.0, RED));
    }

    #[test]
    fn the_problems_of_the_file_have_the_box_color() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-problem-box"));
        let colors = "[colors.light]\nbox-background = \"#ff00ff\"\n";
        change_config(&mut cx, window, colors);
        // The file is refused, so the color of the last good settings stays.
        change_config(&mut cx, window, "[grid]\ncolumns = 2\n");
        let image = screenshot(&mut cx, window);
        dump(&image, "problems");
        let magenta = Rgb {
            r: 255,
            g: 0,
            b: 255,
        };
        // The box ends 8 pixels above the window's bottom, and its text ends 12 pixels above
        // that. The strip between them, clear of the corners, has only the box color.
        assert!(area_is(&image, 20.0..460.0, 221.0..231.0, magenta));
    }

    #[test]
    fn the_palette_in_dark_mode_is_brighter_than_the_focused_terminal() {
        let (mut cx, window) = screenshot_window_with_sidebar(&testing::folder("shot-dark"));
        follow_appearance(&mut cx, window, gpui::WindowAppearance::Dark);
        let theme = Theme::dark();
        // The strip above the palette's field lies over the first line of the focused
        // terminal, right of its prompt.
        let (xs, ys) = (400.0..600.0, 74.0..80.0);
        let before = screenshot(&mut cx, window);
        assert!(area_is(
            &before,
            xs.clone(),
            ys.clone(),
            theme.terminal_background
        ));

        dispatch(&mut cx, window, CommandPalette);
        let open = screenshot(&mut cx, window);
        dump(&open, "palette-dark");
        assert!(area_is(&open, xs, ys, theme.box_background));
        assert!(theme.box_background.r > theme.terminal_background.r);
    }
}

#[gpui::test]
fn a_written_setting_applies_at_once(cx: &mut TestAppContext) {
    let folder = testing::folder("write");
    let path = folder.join("ruta").join("config.toml");
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();

    cx.update(|_, cx| settings::write("grid.columns", 30, cx));
    wait_for("the new grid size", &mut cx, |cx| {
        grid_size(&window, cx) == (30, 12)
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[grid]\ncolumns = 30\n"
    );
}

#[gpui::test]
fn a_setting_that_cant_be_written_says_why_under_the_config_files_heading(cx: &mut TestAppContext) {
    let folder = testing::folder("write-refused");
    let path = folder.join("config.toml");
    std::fs::write(&path, "[font\n").unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::set_config_path(path.clone(), cx));

    cx.update(|_, cx| settings::write("font.size", 14.0, cx));
    wait_for("the problem", &mut cx, |cx| {
        !problems(&window, cx).is_empty()
    });
    assert_eq!(
        problem_headings(&window, &mut cx),
        vec![format!(
            "{} has a problem, so the last good settings stay:",
            path.display()
        )]
    );
    assert_eq!(
        problems(&window, &mut cx),
        vec!["Ruta didn't write font.size: the file isn't valid TOML"]
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[font\n");

    std::fs::write(&path, "[font]\n").unwrap();
    cx.update(|_, cx| settings::write("font.size", 14.0, cx));
    wait_for("the problem goes", &mut cx, |cx| {
        problems(&window, cx).is_empty()
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font]\nsize = 14.0\n"
    );
}

#[gpui::test]
fn writes_of_one_key_in_a_row_leave_the_last_value(cx: &mut TestAppContext) {
    let folder = testing::folder("write-order");
    let path = folder.join("config.toml");
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| {
        settings::set_config_path(path.clone(), cx);
        for lines in [1000, 2000, 3000, 4000] {
            settings::write("scrollback", lines, cx);
        }
    });
    wait_for("the last value", &mut cx, |_| {
        std::fs::read_to_string(&path).is_ok_and(|text| text == "scrollback = 4000\n")
    });
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "scrollback = 4000\n"
    );
}

/// The terminal background of the colors that show.
fn terminal_background(cx: &mut VisualTestContext) -> Rgb {
    cx.update(|_, cx| look::theme(cx).terminal_background)
}

#[gpui::test]
fn switch_light_and_dark_forces_the_other_appearance_in_every_window_and_keeps_the_files_comments(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("switch-appearance");
    let path = folder.join("ruta").join("config.toml");
    testing::write(
        &folder,
        "ruta/config.toml",
        "# Mine\neditor = \"vim\" # the one\n\n[grid]\ncolumns = 30\n",
    );
    let (_, mut other) = open(&folder, cx);
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();
    let (light, dark) = (
        crate::colors::Theme::light().terminal_background,
        crate::colors::Theme::dark().terminal_background,
    );
    assert_eq!(terminal_background(&mut cx), light);
    assert_eq!(terminal_background(&mut other), light);

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("switch light and dark", &mut cx);
    wait_for("the dark colors", &mut cx, |cx| {
        terminal_background(cx) == dark
    });
    other.run_until_parked();
    assert_eq!(terminal_background(&mut other), dark);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Mine\neditor = \"vim\" # the one\ntheme-mode = \"dark\"\n\n[grid]\ncolumns = 30\n"
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("switch light and dark", &mut cx);
    wait_for("the light colors", &mut cx, |cx| {
        terminal_background(cx) == light
    });
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("theme-mode = \"light\"\n")
    );
}

#[gpui::test]
fn follow_the_systems_appearance_writes_system_and_shows_the_systems_colors(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("follow-appearance");
    let path = folder.join("ruta").join("config.toml");
    testing::write(
        &folder,
        "ruta/config.toml",
        "theme-mode = \"dark\" # at night\n",
    );
    let (_, mut cx) = open(&folder, cx);
    cx.update(|_, cx| settings::watch(path.clone(), |_| {}, cx));
    cx.run_until_parked();
    assert_eq!(
        terminal_background(&mut cx),
        crate::colors::Theme::dark().terminal_background
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("follow the system's appearance", &mut cx);
    let light = crate::colors::Theme::light().terminal_background;
    wait_for("the system's light colors", &mut cx, |cx| {
        terminal_background(cx) == light
    });
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "theme-mode = \"system\" # at night\n"
    );
}
