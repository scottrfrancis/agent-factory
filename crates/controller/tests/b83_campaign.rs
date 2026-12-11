//! Acceptance tests for `controller campaign add FILE` (docs/line-backlogs.md 2.7, and B-83's
//! section 5): an eval campaign is a file listing its items and each setting's commit, and the
//! controller renders every item from its setting's commit and appends them to the campaign's
//! line in the file's order, each part 2 naming its part 1 item in `after`.
//!
//! The campaign file is TOML:
//!
//! ```toml
//! line = "D"                    # the campaign's line
//! [settings]                    # each setting's commit: anything `git rev-parse` takes in the checkout
//! base  = "<commit>"
//! tuned = "<commit>"
//!
//! [[items]]                     # in the order to run
//! day = 5
//! part = 1
//! setting = "base"
//! round = 1
//! issue = 311                   # the rerun issue opened for the item (only hasami's intake opens issues)
//! ```
//!
//! `campaign add` reads each issue with `gh issue view`, renders each item from its setting's
//! commit of the checkout in the working directory (mode `rerun`, run 1, `round` from the file,
//! `added_by` naming the campaign), and appends the items at the back in the file's order, with
//! ids from the line's next number. A part 2 item's `after` is the id of the item of the same day,
//! part 1, same setting and same round, which must be earlier in the file, and its `start` is
//! `after`; a part 1's `after` is empty and its `start` `empty`. The line's `fill` becomes
//! `manual`, so the controller does not also add an unpinned item for the rerun issues the
//! campaign opened. Everything is checked and rendered before anything is appended: a campaign
//! that cannot be added whole is an error that changes nothing. It writes only through the
//! controller's handle.

mod b83_common;

use std::fs;

use b83_common::*;
use factory_core::line::{Fill, Op, Position};

/// Six items: part 1 of base round 1, base round 2 and tuned round 1, then their part 2s, in an
/// order that makes the match by round and setting matter.
fn campaign(c: &Cli, items: &[(u8, &str, u32, u64)]) -> std::path::PathBuf {
    let mut text = format!("line = \"D\"\n\n[settings]\nbase = \"{}\"\ntuned = \"{}\"\n", c.checkout.c1, c.checkout.c2);
    for (part, setting, round, issue) in items {
        text.push_str(&format!("\n[[items]]\nday = 5\npart = {part}\nsetting = \"{setting}\"\nround = {round}\nissue = {issue}\n"));
    }
    let path = c.w.root.join("campaign.toml");
    fs::write(&path, text).unwrap();
    path
}

const SIX: [(u8, &str, u32, u64); 6] =
    [(1, "base", 1, 311), (1, "base", 2, 312), (1, "tuned", 1, 313), (2, "base", 1, 314), (2, "base", 2, 315), (2, "tuned", 1, 316)];

fn world(name: &str) -> Cli {
    let mut c = cli(name);
    for (part, _, _, issue) in SIX {
        c.rerun(issue, part, &["rig-d"]);
    }
    c
}

#[test]
fn a_campaign_files_items_are_appended_in_order_each_from_its_settings_commit() {
    let c = world("campaign-order");
    let file = campaign(&c, &SIX);
    let before = c.snapshot();
    c.ok(&["campaign", "add", &file.display().to_string()]);
    let ids: Vec<String> = (1..=6).map(|n| format!("D-{n:04}")).collect();
    assert_eq!(c.reader("D").order().unwrap(), ids, "in the file's order");
    for p in changed(&before, &c.snapshot()) {
        assert!(p.ends_with("/backlog.jsonl") || p.ends_with("/control.json") || p.contains("/items/"), "campaign add wrote {p}");
    }
    for (n, (part, setting, round, issue)) in SIX.iter().enumerate() {
        let item = c.reader("D").item(&ids[n]).unwrap().unwrap();
        let commit = if *setting == "base" { &c.checkout.c1 } else { &c.checkout.c2 };
        let marker = if *setting == "base" { "[one]" } else { "[two]" };
        assert_eq!((item.issue, item.part, item.round, item.mode.as_str(), item.run), (*issue, *part, *round, "rerun", 1), "item {n}");
        assert!(item.added_by.contains("campaign"), "{}", item.added_by);
        assert_pin(&c.line_dir("D"), &item, commit);
        let node = bundle_dir(&c.line_dir("D"), &item).join("nodes/D1");
        assert!(read(&node, "work/AGENTS.md").contains(marker), "item {n} from the {setting} commit");
        assert!(read(&node, "prompt.md").contains(&format!("part {part}")));
        assert_eq!(item.limits.wall_seconds, if *setting == "base" { 2700 } else { 1800 }, "the setting's own rigs.toml");
    }
}

#[test]
fn each_part_two_names_its_part_one_item_of_the_same_setting_and_round() {
    let c = world("campaign-after");
    c.ok(&["campaign", "add", &campaign(&c, &SIX).display().to_string()]);
    let r = c.reader("D");
    for id in ["D-0001", "D-0002", "D-0003"] {
        let i = r.item(id).unwrap().unwrap();
        assert_eq!((i.after.as_str(), i.start.as_str()), ("", "empty"), "{id} is a part 1");
    }
    for (id, part1) in [("D-0004", "D-0001"), ("D-0005", "D-0002"), ("D-0006", "D-0003")] {
        let i = r.item(id).unwrap().unwrap();
        assert_eq!((i.after.as_str(), i.start.as_str()), (part1, "after"), "{id}");
    }
    // The runner takes a part 2 only once its part 1 has a result: with none, the first item is next.
    assert_eq!(r.next().unwrap().unwrap().id, "D-0001");
}

#[test]
fn the_campaigns_line_is_filled_by_hand_only() {
    let c = world("campaign-manual");
    assert_eq!(c.reader("D").control().unwrap().fill, Fill::Auto);
    c.ok(&["campaign", "add", &campaign(&c, &SIX[..2]).display().to_string()]);
    assert_eq!(c.reader("D").control().unwrap().fill, Fill::Manual);
}

#[test]
fn a_second_campaign_appends_behind_the_first() {
    let mut c = world("campaign-twice");
    c.rerun(317, 1, &["rig-d"]);
    c.ok(&["campaign", "add", &campaign(&c, &SIX[..1]).display().to_string()]);
    c.ok(&["campaign", "add", &campaign(&c, &[(1, "tuned", 1, 317)]).display().to_string()]);
    assert_eq!(c.reader("D").order().unwrap(), ["D-0001", "D-0002"]);
    let ops = c.reader("D").ops().unwrap();
    assert!(ops.iter().all(|o| matches!(o, Op::Add { position: Position::Back, .. })), "every item at the back");
}

#[test]
fn a_part_two_with_no_earlier_part_one_of_its_setting_and_round_is_an_error_that_changes_nothing() {
    let c = world("campaign-orphan");
    let before = c.snapshot();
    // Part 2 of base round 2 with only round 1's part 1 before it.
    let file = campaign(&c, &[(1, "base", 1, 311), (2, "base", 2, 315)]);
    let err = c.fails(&["campaign", "add", &file.display().to_string()]);
    assert!(err.contains("315"), "the error says which item: {err}");
    // Part 2 before its part 1.
    let file = campaign(&c, &[(2, "base", 1, 314), (1, "base", 1, 311)]);
    let err = c.fails(&["campaign", "add", &file.display().to_string()]);
    assert!(err.contains("314"), "the error names the item whose part 1 comes later or not at all: {err}");
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new(), "nothing appended, nothing rendered, no control written");
}

#[test]
fn a_campaign_naming_an_unknown_setting_commit_or_issue_is_an_error_that_changes_nothing() {
    let c = world("campaign-bad");
    let before = c.snapshot();
    let err = c.fails(&["campaign", "add", &campaign(&c, &[(1, "base", 1, 311), (1, "nosuch", 1, 312)]).display().to_string()]);
    assert!(err.contains("nosuch"), "{err}");
    let err = c.fails(&["campaign", "add", &campaign(&c, &[(1, "base", 1, 311), (1, "base", 2, 999)]).display().to_string()]);
    assert!(err.contains("999"), "{err}");
    let text = fs::read_to_string(c.w.root.join("campaign.toml")).unwrap();
    let bad = text.replace(&c.checkout.c1, "0123456789abcdef0123456789abcdef01234567");
    let file = c.w.root.join("bad.toml");
    fs::write(&file, bad).unwrap();
    let err = c.fails(&["campaign", "add", &file.display().to_string()]);
    assert!(err.contains("0123456789abcdef"), "{err}");
    let err = c.fails(&["campaign", "add", &c.w.root.join("missing.toml").display().to_string()]);
    assert!(err.contains("missing.toml"), "{err}");
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new());
}

#[test]
fn an_issue_for_another_day_or_part_than_its_item_is_an_error() {
    let c = world("campaign-mismatch");
    let before = c.snapshot();
    // Issue 314 is part 2; the item says part 1.
    let err = c.fails(&["campaign", "add", &campaign(&c, &[(1, "base", 1, 314)]).display().to_string()]);
    assert!(err.contains("314"), "{err}");
    assert_eq!(changed(&before, &c.snapshot()), Vec::<String>::new());
}
