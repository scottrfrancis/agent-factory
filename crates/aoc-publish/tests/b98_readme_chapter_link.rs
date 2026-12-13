//! Acceptance tests for B-98 (docs/plan.md#publish): a rig's `README.md` is published with its
//! chapter link pointing at the day's `book.md`. The harness is B-67's, copied into
//! `b98_common/mod.rs`; every page, answer and source is made up.
//!
//! The data repo holds the explainer's README at `2026/rigs/<rig>/day-05/README.md`, where day 5's
//! chapter is `../../../book/day-05.md`. The public PR holds it at `2026/day-05/<rig>/README.md`,
//! beside `2026/day-05/book.md`, so the link target there is `../book.md`.
//!
//! API fixed here, all of it output:
//!
//! * In a published README, each markdown link target `../../../book/day-05.md` (the text inside
//!   `](` and `)`) becomes `../book.md`, and every other byte is as it was, whatever surrounds it.
//! * A link to another day's chapter, and any text outside a link target, is left as it is.
//! * A README with no such link is published byte for byte.
//! * The README on the data repo keeps its link.
//!
//! Some cases (no link, other day, data repo) pass on a tree that changes nothing, so each pairs
//! its assertion with a second README that holds day 5's link and must be replaced: a run that
//! does not do B-98 fails them all.

mod b98_common;

use b98_common::*;

/// The README the explainer writes for a crate (`crate_readme` in the controller's explainer).
fn explainer_readme(rig: &str) -> String {
    format!(
        "# {rig}, day 5\n\n- [Decision record](DECISION.md): why this design.\n\
         - [The day's chapter](../../../book/day-05.md): the principle, and this rig's design beside the others'.\n"
    )
}

fn readme_data(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-05/README.md")
}

fn publish(w: &World) {
    let o = w.backfill();
    assert_opened(w, &o);
}

#[test]
fn the_chapter_link_of_the_day_is_published_pointing_at_the_books_in_the_same_day_folder() {
    let w = World::new("link");
    w.seed_data(&readme_data("rig-a"), &explainer_readme("rig-a"), "readmes");
    publish(&w);
    let want = explainer_readme("rig-a").replace("](../../../book/day-05.md)", "](../book.md)");
    assert_eq!(w.pr_raw(&pr_path("rig-a", "README.md")), want);
    assert!(w.pr_raw(&pr_path("rig-a", "README.md")).contains("[The day's chapter](../book.md): the principle"));
}

#[test]
fn only_the_link_target_changes_and_every_other_byte_is_copied_as_it_was() {
    let w = World::new("bytes");
    // CRLF endings, non-ASCII text, a second link of the same chapter, a mention outside a link,
    // another relative link, trailing spaces and no final newline.
    let text = "# rig-a, day 5\r\n\r\nWhy: caf\u{e9} \u{2014} the heap.  \r\n\
        - [chapter](../../../book/day-05.md) and [again](../../../book/day-05.md)\r\n\
        - [other](../../../book/other.md) [plan](PLAN.md)\r\n\
        The path `../../../book/day-05.md` in code stays.\r\n\
        See ../../../book/day-05.md plainly.\t \r\n\
        last line, no newline";
    w.seed_data(&readme_data("rig-a"), text, "a README");
    publish(&w);
    let want = text.replace("](../../../book/day-05.md)", "](../book.md)");
    assert_ne!(want, text);
    assert_eq!(w.pr_raw(&pr_path("rig-a", "README.md")), want);
}

#[test]
fn a_readme_with_no_chapter_link_is_published_byte_for_byte() {
    let w = World::new("nolink");
    let plain = "# rig-b, day 5\n\nNo links here, only [the decision](DECISION.md) and ../../../book text.\n";
    w.seed_data(&readme_data("rig-b"), plain, "a plain README");
    w.seed_data(&readme_data("rig-a"), &explainer_readme("rig-a"), "a linked README");
    publish(&w);
    assert_eq!(w.pr_raw(&pr_path("rig-b", "README.md")), plain);
    // The run did replace a link where there was one.
    assert!(w.pr_raw(&pr_path("rig-a", "README.md")).contains("](../book.md)"));
}

#[test]
fn a_link_to_another_days_chapter_is_left_as_it_was() {
    let w = World::new("otherday");
    let text = "# rig-a, day 5\n\n- [yesterday](../../../book/day-04.md)\n- [tomorrow](../../../book/day-06.md)\n\
        - [today](../../../book/day-05.md)\n- [a longer day](../../../book/day-15.md)\n";
    w.seed_data(&readme_data("rig-a"), text, "a README");
    publish(&w);
    let want = "# rig-a, day 5\n\n- [yesterday](../../../book/day-04.md)\n- [tomorrow](../../../book/day-06.md)\n\
        - [today](../book.md)\n- [a longer day](../../../book/day-15.md)\n";
    assert_eq!(w.pr_raw(&pr_path("rig-a", "README.md")), want);
}

#[test]
fn the_readme_on_the_data_repo_keeps_its_link() {
    let w = World::new("dataunchanged");
    let text = explainer_readme("rig-a");
    w.seed_data(&readme_data("rig-a"), &text, "a README");
    publish(&w);
    assert!(w.pr_raw(&pr_path("rig-a", "README.md")).contains("](../book.md)"));
    // The checkout and `main` of the data repo both still hold the explainer's text.
    assert_eq!(std::fs::read_to_string(w.data.join(readme_data("rig-a"))).unwrap(), text);
    assert_eq!(git(&w.data_bare, &["show", &format!("main:{}", readme_data("rig-a"))]), text.trim());
}
