//! Acceptance tests for B-102 (docs/plan.md, "B-102 lets a laptop seat name omp's other default
//! tools"): a seat's `omp.tools` may name `find`, `task`, `wait`, `lsp`, `ast_edit` and `debug`
//! besides the eight it takes today, fourteen in all. `af-remote` starts omp with `--tools` and
//! the names in the seat's order, and still refuses `web_search`, `ask` and any unknown name.
//!
//! No new public item: the real `af-remote` against the fake laptop of tests/b68_common
//! (tests/b100_common's `accepted` and `refused`), and `OmpSettings::parse`.
//!
//! A test of a case that passes on today's code is paired with an assertion that fails on it.

#![allow(dead_code)]

mod b100_common;
mod b68_common;

use b100_common::*;
use controller::af_remote::OmpSettings;
use serde_json::json;

const TODAY: [&str; 8] = ["read", "edit", "write", "bash", "grep", "glob", "todo", "eval"];
const NEW: [&str; 6] = ["find", "task", "wait", "lsp", "ast_edit", "debug"];

fn tools_seat(tools: &[&str]) -> String {
    seat_json_of(Some("omp"), json!({ "omp": { "tools": tools } }))
}

fn value_after<'a>(cmd: &'a [String], flag: &str) -> &'a str {
    let at = cmd.iter().position(|a| a == flag).unwrap_or_else(|| panic!("no {flag} in {cmd:?}"));
    &cmd[at + 1]
}

#[test]
fn a_seat_naming_all_fourteen_tools_is_accepted_and_starts_omp_with_them_in_the_seats_order() {
    // Not the order of the lists above, so an implementation that sorts or reuses a list fails.
    let all = [
        "task", "read", "debug", "edit", "find", "write", "wait", "bash", "lsp", "grep", "ast_edit", "glob", "todo", "eval",
    ];
    assert_eq!(all.len(), 14);
    let (_lap, cmd) = accepted("b102-all", &tools_seat(&all));
    assert_eq!(cmd[0], "omp", "{cmd:?}");
    assert_eq!(value_after(&cmd, "--tools"), all.join(","), "{cmd:?}");
    assert_eq!(cmd.iter().filter(|a| a.as_str() == "--tools").count(), 1, "{cmd:?}");
}

#[test]
fn each_of_the_six_new_tools_is_accepted_alone() {
    for t in NEW {
        let (_lap, cmd) = accepted(&format!("b102-{t}"), &tools_seat(&[t]));
        assert_eq!(value_after(&cmd, "--tools"), t, "{cmd:?}");
    }
}

#[test]
fn a_new_tool_beside_today_tools_starts_omp_with_the_rest_of_the_command_as_today() {
    let (_lap, with_find) = accepted("b102-find-bash", &tools_seat(&["bash", "find"]));
    let (_lap, today) = accepted("b102-bash", &tools_seat(&["bash"]));
    assert_eq!(value_after(&with_find, "--tools"), "bash,find");
    let swap = |c: &[String]| c.iter().map(|a| if a == "bash" || a == "bash,find" { "T".to_string() } else { a.clone() }).collect::<Vec<_>>();
    assert_eq!(swap(&with_find), swap(&today), "only --tools differs");
}

#[test]
fn omp_settings_take_the_fourteen_tools_and_keep_their_order() {
    for t in TODAY.iter().chain(NEW.iter()) {
        assert!(OmpSettings::parse(&json!({ "tools": [t] })).is_ok(), "{t} is accepted");
    }
    let all: Vec<&str> = NEW.iter().chain(TODAY.iter()).copied().collect();
    let s = OmpSettings::parse(&json!({ "tools": all })).expect("fourteen are accepted");
    assert_eq!(s.tools, Some(all.iter().map(|t| t.to_string()).collect::<Vec<_>>()));
}

#[test]
fn af_remote_refuses_web_search_ask_and_an_unknown_tool_each() {
    // The control (fails on today's code): a seat of the new tools is accepted.
    accepted("b102-control", &tools_seat(&["read", "find", "task"]));
    refused("b102-web-search", &tools_seat(&["read", "find", "web_search"]), "web_search");
    refused("b102-ask", &tools_seat(&["read", "find", "ask"]), "ask");
    refused("b102-unknown", &tools_seat(&["read", "find", "teleport"]), "teleport");
    refused("b102-web-search-alone", &tools_seat(&["web_search"]), "web_search");
}

#[test]
fn omp_settings_refuse_web_search_ask_and_an_unknown_tool_naming_the_tool() {
    assert!(OmpSettings::parse(&json!({ "tools": ["find"] })).is_ok(), "the control (fails on today's code)");
    for bad in ["web_search", "ask", "teleport"] {
        let e = OmpSettings::parse(&json!({ "tools": ["read", bad] })).expect_err(&format!("{bad} is refused"));
        assert!(e.contains(bad), "the error names the tool: {e}");
    }
}
