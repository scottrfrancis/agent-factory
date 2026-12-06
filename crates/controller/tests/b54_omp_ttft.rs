//! Acceptance tests for B-54, time to first token (docs/plan.md#line-g-on-bladerunner14).
//!
//! API fixed by these tests: `controller::usage::first_token_seconds_reported(harness: &str,
//! stream: &str) -> Option<f64>` is the `ttft` (milliseconds) over 1000 of the first assistant
//! `message_end` that carries one, for `omp`, and `None` for any other harness or a stream with
//! none. This file cannot compile on the base commit, which has no such function.

use controller::usage::first_token_seconds_reported;

const TWO_TOOLS: &str = include_str!("fixtures/omp-two-tools.jsonl");
const NO_TOOLS: &str = include_str!("fixtures/omp-no-tools.jsonl");

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn time_to_first_token_is_the_first_assistant_messages_ttft() {
    let t = first_token_seconds_reported("omp", TWO_TOOLS).expect("omp reports ttft");
    assert!(close(t, 15.768304536999996), "{t}");
    let t = first_token_seconds_reported("omp", NO_TOOLS).unwrap();
    assert!(close(t, 9.736305767), "{t}");
}

#[test]
fn time_to_first_token_is_none_where_a_stream_reports_none() {
    assert_eq!(first_token_seconds_reported("omp", ""), None);
    let none = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":100}}\n";
    assert_eq!(first_token_seconds_reported("omp", none), None);
    assert_eq!(first_token_seconds_reported("pi", TWO_TOOLS), None, "only omp's");
    assert_eq!(first_token_seconds_reported("claude-code", TWO_TOOLS), None);
    let skipped = "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"duration\":100}}\n\
                   {\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"ttft\":250}}\n";
    assert_eq!(first_token_seconds_reported("omp", skipped), Some(0.25), "the first message that carries one");
}

