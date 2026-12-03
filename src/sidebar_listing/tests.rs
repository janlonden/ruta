//! Tests of the listing on a scratch git repo, without a window or a shell.

use gpui::{Entity, TestAppContext};

use super::*;
use crate::sidebar::{Entry, View};
use crate::testing::{self, write, write_bytes};

/// A listing that follows `folder`.
fn follow(folder: &Path, cx: &mut TestAppContext) -> Entity<SidebarListing> {
    cx.executor().allow_parking();
    let listing = cx.new(|_| SidebarListing::new());
    listing.update(cx, |listing, cx| listing.follow(folder.to_path_buf(), cx));
    listing
}

/// Runs the app until a condition that git or the file watcher makes true holds. The clock
/// moves too, so the wait after a change ends.
fn wait_for(
    what: &str,
    cx: &mut TestAppContext,
    mut condition: impl FnMut(&mut TestAppContext) -> bool,
) {
    testing::wait_for(what, || {
        cx.executor().advance_clock(SETTLE);
        cx.run_until_parked();
        condition(cx)
    });
}

/// The entries of the current view, as `<area> <path>` for a change and the path for a file.
fn entries(listing: &Entity<SidebarListing>, cx: &mut TestAppContext) -> Vec<String> {
    listing.read_with(cx, |listing, _| {
        listing
            .sidebar()
            .entries()
            .iter()
            .map(|entry| match entry {
                Entry::Change(change) => {
                    format!("{:?} {}", change.area, testing::slashed(&change.path))
                }
                Entry::File { file, .. } => testing::slashed(&file.path),
            })
            .collect()
    })
}

#[gpui::test]
fn the_listing_finds_the_root_of_a_folder_below_it_and_lists_the_tree(cx: &mut TestAppContext) {
    let repo = testing::repo("listing-root", &[("a.txt", "a\n"), ("src/b.rs", "b\n")]);
    let listing = follow(&repo.join("src"), cx);
    wait_for("the tree is listed", cx, |cx| {
        entries(&listing, cx) == ["src", "a.txt"]
    });
    let root = listing.read_with(cx, |listing, _| {
        listing
            .sidebar()
            .location()
            .map(|location| location.root.clone())
    });
    assert_eq!(root, Some(repo.clone()));
    assert_eq!(
        listing.read_with(cx, |listing, _| listing.folder().map(Path::to_path_buf)),
        Some(repo.join("src"))
    );
}

#[gpui::test]
fn the_listing_lists_a_file_written_after_it_listed(cx: &mut TestAppContext) {
    let repo = testing::repo("listing-watch", &[("a.txt", "a\n")]);
    let listing = follow(&repo, cx);
    wait_for("the tree is listed", cx, |cx| {
        entries(&listing, cx) == ["a.txt"]
    });
    write(&repo, "b.txt", "new\n");
    wait_for("the new file is listed", cx, |cx| {
        entries(&listing, cx) == ["a.txt", "b.txt"]
    });
    listing.update(cx, |listing, cx| {
        listing.change(|sidebar| sidebar.switch_to(View::ChangesList), cx);
    });
    wait_for("the changes list has the new file", cx, |cx| {
        entries(&listing, cx) == ["Untracked b.txt"]
    });
}

#[gpui::test]
fn showing_git_ignored_files_lists_the_tree_again(cx: &mut TestAppContext) {
    let repo = testing::repo("listing-ignored", &[(".gitignore", "*.log\n")]);
    write_bytes(&repo, "debug.log", b"");
    let listing = follow(&repo, cx);
    wait_for("the ignored file is hidden", cx, |cx| {
        entries(&listing, cx) == [".gitignore"]
    });
    let effect = listing.update(cx, |listing, cx| listing.act(Sidebar::toggle_ignored, cx));
    assert_eq!(effect, Effect::Relist);
    wait_for("the ignored file is listed", cx, |cx| {
        entries(&listing, cx) == [".gitignore", "debug.log"]
    });
}

#[gpui::test]
fn a_repo_made_in_the_followed_folder_shows_its_branch_and_changes(cx: &mut TestAppContext) {
    let folder = testing::folder("listing-init");
    write(&folder, "a.txt", "a\n");
    let listing = follow(&folder, cx);
    wait_for("the tree is listed", cx, |cx| {
        entries(&listing, cx) == ["a.txt"]
    });
    testing::git(&folder, &["init", "-q", "-b", "main"]);
    let branch = |cx: &mut TestAppContext| {
        listing.read_with(cx, |listing, _| listing.sidebar().branch().cloned())
    };
    wait_for("the branch shows", cx, |cx| {
        branch(cx).as_deref() == Some("main")
    });
    listing.update(cx, |listing, cx| {
        listing.change(|sidebar| sidebar.switch_to(View::ChangesList), cx);
    });
    assert_eq!(entries(&listing, cx), ["Untracked a.txt"]);
}

/// What the sidebar says about its folder, such as that it can't watch it.
fn message(listing: &Entity<SidebarListing>, cx: &mut TestAppContext) -> Option<String> {
    listing.read_with(cx, |listing, _| {
        listing.sidebar().message().map(ToString::to_string)
    })
}

#[gpui::test]
fn a_folder_that_cant_be_watched_shows_a_message_until_a_watched_folder_follows(
    cx: &mut TestAppContext,
) {
    // A folder that doesn't exist can't be watched on any platform.
    let gone = testing::folder("listing-unwatched").join("gone");
    let listing = follow(&gone, cx);
    wait_for("the sidebar says it can't watch the folder", cx, |cx| {
        message(&listing, cx).is_some_and(|message| message.starts_with("Ruta can't watch"))
    });
    let repo = testing::repo("listing-watched-again", &[("a.txt", "a\n")]);
    listing.update(cx, |listing, cx| listing.follow(repo.clone(), cx));
    wait_for("the tree is listed", cx, |cx| {
        entries(&listing, cx) == ["a.txt"]
    });
    write(&repo, "b.txt", "new\n");
    wait_for("the watch lists the new file", cx, |cx| {
        entries(&listing, cx) == ["a.txt", "b.txt"]
    });
    assert_eq!(message(&listing, cx), None);
}
