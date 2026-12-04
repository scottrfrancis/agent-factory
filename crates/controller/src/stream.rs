//! Counters read from a harness's streaming output.
//!
//! Claude Code with `--output-format stream-json --verbose` writes one JSON
//! object per line. The counters feed the record and the Control Tower.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// What a run has done so far, counted from its event stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counters {
    /// `assistant` events.
    pub turns: u64,
    /// `tool_use` content blocks.
    pub tool_calls: u64,
    /// `Bash` tool calls whose command contains `cargo test`.
    pub test_runs: u64,
    /// `Bash` calls containing `cargo build` whose result has `is_error: true`.
    pub failed_builds: u64,
    /// The `type` of the last line that is a JSON object with a `type`.
    pub last_event: String,
    /// Tokens of every type the model reported (input, cache writes, cache
    /// reads and output), counted once per message.
    pub tokens: u64,
}

impl Counters {
    /// Reads a whole recorded stream. Lines that are not JSON objects with a
    /// `type` are skipped.
    pub fn from_stream(text: &str) -> Counters {
        let mut reader = StreamReader::default();
        for line in text.lines() {
            reader.observe(line);
        }
        reader.counters
    }
}

/// Reads a stream one line at a time, as the run produces it.
#[derive(Debug, Default)]
pub struct StreamReader {
    pub counters: Counters,
    /// The command of each `Bash` tool call, by tool-use id.
    bash: HashMap<String, String>,
    /// Tokens by message id: Claude Code repeats a message's usage on each of
    /// its content blocks, so the last figure per message counts.
    usage: HashMap<String, u64>,
    /// Tool results already counted, so a repeated result counts once.
    results: HashSet<String>,
    anonymous_tokens: u64,
}

impl StreamReader {
    /// Folds one line into the counters.
    pub fn observe(&mut self, line: &str) {
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line.trim()) else {
            return;
        };
        let Some(kind) = event.get("type").and_then(Value::as_str) else {
            return;
        };
        self.counters.last_event = kind.to_string();
        let message = event.get("message");
        let blocks = message
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        match kind {
            "assistant" => {
                self.counters.turns += 1;
                for block in blocks.iter().filter(|b| block_type(b) == Some("tool_use")) {
                    self.tool_use(block);
                }
                if let Some(m) = message {
                    self.tokens(m);
                }
            }
            "user" => {
                for block in blocks.iter().filter(|b| block_type(b) == Some("tool_result")) {
                    self.tool_result(block);
                }
            }
            _ => {}
        }
        self.counters.tokens = self.usage.values().sum::<u64>() + self.anonymous_tokens;
    }

    fn tool_use(&mut self, block: &Value) {
        self.counters.tool_calls += 1;
        if block.get("name").and_then(Value::as_str) != Some("Bash") {
            return;
        }
        let command = block
            .get("input")
            .and_then(|i| i.get("command"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if command.contains("cargo test") {
            self.counters.test_runs += 1;
        }
        if let Some(id) = block.get("id").and_then(Value::as_str) {
            self.bash.insert(id.to_string(), command.to_string());
        }
    }

    fn tool_result(&mut self, block: &Value) {
        let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else { return };
        let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
        let is_build = self.bash.get(id).is_some_and(|c| c.contains("cargo build"));
        if failed && is_build && self.results.insert(id.to_string()) {
            self.counters.failed_builds += 1;
        }
    }

    fn tokens(&mut self, message: &Value) {
        let Some(usage) = message.get("usage") else { return };
        let n: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"]
            .iter()
            .filter_map(|k| usage.get(k).and_then(Value::as_u64))
            .sum();
        match message.get("id").and_then(Value::as_str) {
            Some(id) => {
                self.usage.insert(id.to_string(), n);
            }
            None => self.anonymous_tokens += n,
        }
    }
}

fn block_type(block: &Value) -> Option<&str> {
    block.get("type").and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_repeated_on_each_block_of_a_message_counts_once() {
        let line = |id: &str, out: u64| {
            format!(
                r#"{{"type":"assistant","message":{{"id":"{id}","content":[],"usage":{{"input_tokens":10,"cache_read_input_tokens":5,"output_tokens":{out}}}}}}}"#
            )
        };
        let text = [line("m1", 1), line("m1", 3), line("m2", 2)].join("\n");
        let c = Counters::from_stream(&text);
        assert_eq!(c.tokens, (10 + 5 + 3) + (10 + 5 + 2));
        assert_eq!(c.turns, 3);
    }

    #[test]
    fn a_failed_result_for_a_non_build_call_is_not_a_failed_build() {
        let text = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true}]}}"#;
        assert_eq!(Counters::from_stream(text).failed_builds, 0);
    }

    #[test]
    fn json_that_is_not_an_object_is_skipped() {
        let c = Counters::from_stream("{\"type\":\"user\"}\n[1,2]\n\"x\"\n{\"no\":\"type\"}");
        assert_eq!(c.last_event, "user");
    }
}
