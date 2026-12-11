//! Acceptance tests for B-95's README block (docs/plan.md#publish). Fixtures are made up; the
//! world is described in `b95_common/mod.rs`.
//!
//! API fixed here: the PR's `README.md` is the public repo's `main` README (as `origin/main`
//! holds it when the run starts, not a stale working tree) with only the text between the line
//! `<!-- scorecard:start -->` and the line `<!-- scorecard:end -->` replaced; the marker lines and
//! every other byte stay. A README without exactly one start marker followed by one end marker
//! makes the run print `failed` and exit 1, with nothing published to either repo.

mod b95_common;

use b95_common::*;

#[test]
fn the_block_is_replaced_and_every_other_byte_of_the_readme_is_unchanged() {
    let w = World::new("block");
    assert_opened(&w, &w.nightly(), 3);
    let out = w.pr_raw(&branch(3), "README.md");

    let before = README.split_once(START).unwrap().0;
    let after = README.split_once(END).unwrap().1;
    assert!(out.starts_with(&format!("{before}{START}\n")), "the text before the block changed:\n{out:?}");
    assert!(out.ends_with(&format!("{END}{after}")), "the text after the block changed:\n{out:?}");
    let middle = block(&out);
    assert!(!middle.contains("OLD-BLOCK-TEXT"), "{middle}");
    assert!(middle.contains("2026/scoreboard.md") && middle.contains('|'), "{middle}");
}

#[test]
fn a_second_publication_replaces_the_block_it_wrote_and_nothing_else() {
    let w = World::new("twice");
    assert_opened(&w, &w.nightly(), 3);
    let first = w.pr_raw(&branch(3), "README.md");
    assert_ne!(first, README, "the first publication left the README alone");
    // The PR merges; the next night (day 4 over) publishes day 4 on top of it.
    std::fs::write(w.public_seed.join("README.md"), &first).unwrap();
    commit_push(&w.public_seed, "merge the scorecard");
    let o = w.run(&["backfill", "4"], dec(5, 7, 0));
    assert_eq!(o.stdout, "opened\n", "{}", o.stderr);
    let second = w.pr_raw(&branch(4), "README.md");
    let (a, b) = (first.split_once(START).unwrap().0, first.split_once(END).unwrap().1);
    assert!(second.starts_with(&format!("{a}{START}\n")) && second.ends_with(&format!("{END}{b}")));
    assert!(block(&second).to_lowercase().contains("day 4"));
    assert_eq!(days_table(&block(&second)).cells.len(), 4);
}

#[test]
fn the_readme_comes_from_the_public_repos_main_not_from_a_stale_checkout() {
    let w = World::new("stale");
    // Someone edits the README on `main` after the checkout was last updated.
    let edited = README.replacen("Intro with unicode", "A line added upstream\r\nIntro with unicode", 1);
    std::fs::write(w.public_seed.join("README.md"), &edited).unwrap();
    commit_push(&w.public_seed, "edit the readme");
    assert_opened(&w, &w.nightly(), 3);
    let out = w.pr_raw(&branch(3), "README.md");
    assert!(out.contains("A line added upstream\r\n"), "the PR reverts an edit on main:\n{out:?}");
    let after = edited.split_once(END).unwrap().1;
    assert!(out.ends_with(&format!("{END}{after}")));
    assert!(!block(&out).contains("OLD-BLOCK-TEXT"), "the block was not replaced");
}

fn assert_readme_fails(name: &str, readme: &str) {
    let w = World::with(name, Opts { readme: readme.to_string(), ..Opts::default() });
    let (public, data) = (w.public_main(), w.data_main());
    let o = w.nightly();
    assert_failed(&o);
    assert_nothing_published(&w, &public, &data);
}

#[test]
fn a_readme_with_no_marker_fails_with_nothing_published() {
    assert_readme_fails("nomarker", "# Title\n\nNo markers here.\n");
}

#[test]
fn a_readme_with_only_one_marker_fails_with_nothing_published() {
    assert_readme_fails("startonly", &format!("# Title\n{START}\nold\n"));
    assert_readme_fails("endonly", &format!("# Title\nold\n{END}\n"));
}

#[test]
fn a_readme_with_two_start_markers_fails_with_nothing_published() {
    assert_readme_fails("twostarts", &format!("# Title\n{START}\na\n{START}\nb\n{END}\n"));
}

#[test]
fn a_readme_with_the_end_marker_before_the_start_fails_with_nothing_published() {
    assert_readme_fails("endfirst", &format!("# Title\n{END}\nold\n{START}\n"));
}

#[test]
fn a_readme_with_two_end_markers_fails_with_nothing_published() {
    assert_readme_fails("twoends", &format!("# Title\n{START}\na\n{END}\nb\n{END}\n"));
}
