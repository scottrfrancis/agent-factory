//! Acceptance tests for B-81, the backlog of a line (docs/line-backlogs.md, 2.2, 2.3 and 2.9).
//!
//! API assumed, in `factory_core::line`:
//!
//! * `Item`: the section 2.2 item, all fields `pub`: `id: String`, `issue: u64`, `year: u16`,
//!   `day: u8`, `part: u8`, `mode: String`, `run: u32`, `round: u32`, `after: String` (empty for a
//!   part 1), `start: String`, `pin: Pin`, `limits: Limits`, `feedback: String`, `bundle: PathBuf`
//!   (a directory path), `added_by: String`, `added_at: String`. `Item::new(id, issue, year, day,
//!   part)` fills the rest with defaults (mode "live", run 1, round 0, empty `after`).
//!   `Pin { commit: String, layers: BTreeMap<String, String> }`, `Limits { wall_seconds: u64,
//!   tokens: u64 }`. `Item` is `Clone + Debug + PartialEq + Serialize + Deserialize`.
//! * `Position`: `Front`, `Back`, `Before(String)`.
//! * `Op`: `Add { item: Item, position: Position }`, `Move { id: String, position: Position }`,
//!   `Remove { id: String }`, `Reset { item: String }`. Each is one JSON object per line of
//!   `backlog.jsonl` with an `"op"` key (`add`, `move`, `remove`, `reset`); a reset is exactly
//!   `{"op":"reset","item":"G-0007"}`.
//! * `fold(&[Op]) -> Vec<String>`: the folded order of item ids. Remove takes the id out of the
//!   order; reset leaves it. An add of an id already in the log, a move or remove of an id not in
//!   the order, and a `Before` of an id not in the order (add: goes to the back; move: no change)
//!   are decided as stated here.
//! * `LineReader::open(dir) -> Result<LineReader, Error>`: read-only; a missing file reads as
//!   empty. `ops()`, `order()` (the fold), `item(id) -> Result<Option<Item>>`, `pending() ->
//!   Result<Vec<String>>` (folded order, no result), `next() -> Result<Option<Item>>` (the first
//!   pending item whose `after` is empty or has a result).
//! * `Controller::open(dir) -> Result<Controller, Error>` (creates the directory) derefs to
//!   `LineReader` and has `append(&Op) -> Result<(), Error>`: one `write` of the JSON and `\n`
//!   to `<dir>/backlog.jsonl`.
//! * `Runner::open(dir)` derefs to `LineReader`, with `write_result(&LineResult)` (see b81_files.rs).
//! * A reader ignores a last line of `backlog.jsonl` with no trailing newline, complete or not.

mod b81_common;

use b81_common::*;
use factory_core::line::{Controller, Item, LineReader, Op, Position, Runner, End, LineResult, fold};

fn add(i: Item, position: Position) -> Op {
    Op::Add { item: i, position }
}
fn id(s: &str) -> String {
    s.to_string()
}
fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
fn ended(i: &str) -> LineResult {
    LineResult { item: id(i), end: End::Done, tokens: 1, seconds: 1, detail: String::new() }
}

#[test]
fn a_fold_of_add_move_remove_and_reset_gives_the_expected_order() {
    let ops = vec![
        add(item("G-1"), Position::Back),
        add(item("G-2"), Position::Back),
        add(item("G-3"), Position::Front),
        // [3, 1, 2]
        add(item("G-4"), Position::Before(id("G-1"))),
        // [3, 4, 1, 2]
        Op::Move { id: id("G-2"), position: Position::Front },
        // [2, 3, 4, 1]
        Op::Move { id: id("G-3"), position: Position::Before(id("G-1")) },
        // [2, 4, 3, 1]
        Op::Move { id: id("G-2"), position: Position::Back },
        // [4, 3, 1, 2]
        Op::Remove { id: id("G-4") },
        // [3, 1, 2]
        Op::Reset { item: id("G-1") },
    ];
    assert_eq!(fold(&ops), ids(&["G-3", "G-1", "G-2"]));
    // Each prefix of the log folds on its own.
    assert_eq!(fold(&ops[..4]), ids(&["G-3", "G-4", "G-1", "G-2"]));
    assert_eq!(fold(&ops[..6]), ids(&["G-2", "G-4", "G-3", "G-1"]));
}

#[test]
fn ops_that_name_an_unknown_or_repeated_id_are_decided_not_guessed() {
    let ops = vec![
        add(item("G-1"), Position::Back),
        add(item("G-2"), Position::Before(id("G-99"))), // unknown anchor: the back
        add(item("G-1"), Position::Front),              // an id is never reused: ignored
        Op::Move { id: id("G-77"), position: Position::Front },
        Op::Remove { id: id("G-88") },
        Op::Reset { item: id("G-66") },
    ];
    assert_eq!(fold(&ops), ids(&["G-1", "G-2"]));
}

#[test]
fn the_log_round_trips_through_the_controller_and_a_reader() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let mut full = item("G-0007");
    full.mode = "rerun".into();
    full.run = 2;
    full.round = 1;
    full.feedback = "case 3 failed".into();
    full.bundle = dir.join("items/G-0007");
    full.pin.commit = "abc123".into();
    full.pin.layers.insert("recipe".into(), "h1".into());
    full.limits.wall_seconds = 2700;
    full.limits.tokens = 500_000;
    full.added_by = "campaign".into();
    c.append(&add(full.clone(), Position::Back)).unwrap();
    c.append(&add(item("G-0008"), Position::Front)).unwrap();
    c.append(&Op::Reset { item: id("G-0007") }).unwrap();

    let r = LineReader::open(&dir).unwrap();
    assert_eq!(r.order().unwrap(), ids(&["G-0008", "G-0007"]));
    assert_eq!(r.item("G-0007").unwrap(), Some(full));
    assert_eq!(r.item("G-9999").unwrap(), None);
    assert_eq!(r.ops().unwrap().len(), 3);
}

#[test]
fn every_operation_is_one_json_line_with_a_trailing_newline() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    c.append(&add(item("G-0001"), Position::Back)).unwrap();
    c.append(&Op::Move { id: id("G-0001"), position: Position::Front }).unwrap();
    c.append(&Op::Remove { id: id("G-0001") }).unwrap();
    c.append(&Op::Reset { item: id("G-0007") }).unwrap();
    let text = std::fs::read_to_string(dir.join("backlog.jsonl")).unwrap();
    assert!(text.ends_with('\n'));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "one line per operation: {text:?}");
    let ops: Vec<String> = lines
        .iter()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["op"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ops, ["add", "move", "remove", "reset"]);
    let reset: serde_json::Value = serde_json::from_str(lines[3]).unwrap();
    assert_eq!(reset, serde_json::json!({"op": "reset", "item": "G-0007"}));
}

#[test]
fn a_last_line_without_a_newline_is_ignored() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    c.append(&add(item("G-0001"), Position::Back)).unwrap();
    let log = dir.join("backlog.jsonl");

    // A torn write: half a JSON object.
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str(r#"{"op":"remove","ite"#);
    std::fs::write(&log, &text).unwrap();
    let r = LineReader::open(&dir).unwrap();
    assert_eq!(r.order().unwrap(), ids(&["G-0001"]));
    assert_eq!(r.ops().unwrap().len(), 1);

    // A last line that parses but has no newline is not yet a whole write either.
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.truncate(text.rfind(r#"{"op":"remove"#).unwrap());
    text.push_str(r#"{"op":"remove","id":"G-0001"}"#);
    std::fs::write(&log, &text).unwrap();
    assert_eq!(r.order().unwrap(), ids(&["G-0001"]), "a reader re-reads the file each time");

    // Once the newline lands, the operation counts.
    text.push('\n');
    std::fs::write(&log, &text).unwrap();
    assert!(r.order().unwrap().is_empty());
}

#[test]
fn an_empty_or_missing_log_is_an_empty_backlog() {
    let dir = line_dir();
    let r = LineReader::open(&dir).unwrap();
    assert!(r.order().unwrap().is_empty());
    assert!(r.pending().unwrap().is_empty());
    assert!(r.next().unwrap().is_none());
}

#[test]
fn an_item_is_pending_until_its_result_exists() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let r = Runner::open(&dir).unwrap();
    c.append(&add(item("G-1"), Position::Back)).unwrap();
    c.append(&add(item("G-2"), Position::Back)).unwrap();
    assert_eq!(c.pending().unwrap(), ids(&["G-1", "G-2"]));
    r.write_result(&ended("G-1")).unwrap();
    assert_eq!(c.pending().unwrap(), ids(&["G-2"]), "done-ness is derived from the results directory");
    assert_eq!(c.order().unwrap(), ids(&["G-1", "G-2"]), "the order itself still holds both");
    assert_eq!(c.next().unwrap().unwrap().id, "G-2");
}

#[test]
fn a_removed_item_is_never_pending() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    c.append(&add(item("G-1"), Position::Back)).unwrap();
    c.append(&add(item("G-2"), Position::Back)).unwrap();
    c.append(&Op::Remove { id: id("G-1") }).unwrap();
    assert_eq!(c.pending().unwrap(), ids(&["G-2"]));
    assert_eq!(c.next().unwrap().unwrap().id, "G-2");
    // Even a result for it, or a move of it, does not bring it back.
    c.append(&Op::Move { id: id("G-1"), position: Position::Front }).unwrap();
    assert_eq!(c.pending().unwrap(), ids(&["G-2"]));
}

#[test]
fn an_item_whose_after_has_no_result_is_passed_over_and_the_next_taken() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    let r = Runner::open(&dir).unwrap();
    c.append(&add(part2("G-2", "G-1"), Position::Back)).unwrap();
    c.append(&add(item("G-3"), Position::Back)).unwrap();
    // G-1 is not in the backlog and has no result: G-2 waits and G-3 runs.
    assert_eq!(c.next().unwrap().unwrap().id, "G-3");
    assert_eq!(c.pending().unwrap(), ids(&["G-2", "G-3"]), "G-2 is pending though not takeable");

    // With nothing else to take, there is nothing to take.
    r.write_result(&ended("G-3")).unwrap();
    assert!(c.next().unwrap().is_none());

    // Once G-1 has a result, of any end, G-2 is taken.
    let mut reset = ended("G-1");
    reset.end = End::Reset;
    r.write_result(&reset).unwrap();
    assert_eq!(c.next().unwrap().unwrap().id, "G-2");
}

#[test]
fn the_first_takeable_item_in_the_folded_order_is_taken() {
    let dir = line_dir();
    let c = Controller::open(&dir).unwrap();
    c.append(&add(item("G-1"), Position::Back)).unwrap();
    c.append(&add(item("G-2"), Position::Back)).unwrap();
    c.append(&add(item("G-3"), Position::Front)).unwrap();
    assert_eq!(c.next().unwrap().unwrap().id, "G-3");
    c.append(&Op::Move { id: id("G-2"), position: Position::Front }).unwrap();
    assert_eq!(c.next().unwrap().unwrap().id, "G-2");
}
