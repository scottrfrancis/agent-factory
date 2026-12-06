//! Counters read from a harness's streaming output.
//!
//! Claude Code with `--output-format stream-json --verbose`, pi with
//! `--mode json` and Codex with `exec --json` each write one JSON object per
//! line. The counters feed the
//! record and the Control Tower (docs/plan.md#record).

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

/// What a run has done so far, counted from its event stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counters {
    /// Claude Code's `assistant` events, pi's `turn_start` events, or Codex's `turn.started`.
    pub turns: u64,
    /// Claude Code's `tool_use` content blocks, pi's `tool_execution_start` events, or
    /// Codex's `item.started` events whose item is a tool (see [`is_codex_tool`]).
    pub tool_calls: u64,
    /// Shell tool calls whose command contains `cargo test`.
    pub test_runs: u64,
    /// Shell calls containing `cargo build` whose result is an error.
    pub failed_builds: u64,
    /// The `type` of the last line that is a JSON object with a `type`.
    pub last_event: String,
    /// Tokens of every type the model reported (input, cache writes, cache
    /// reads and output), counted once per message. pi's usage counts from
    /// assistant `message_end` events only, since `turn_end` repeats it.
    /// Codex's from each `turn.completed`: `input_tokens` and `output_tokens`, which
    /// already hold the cached input and the reasoning output.
    pub tokens: u64,
    /// Whether a `cargo test` reported a failure or a compile error before
    /// the first `cargo test` that reported `test result: ok`: the run went
    /// red, then green (docs/plan.md#controller). On part 2 a pass before any
    /// failure is a baseline and does not settle it (docs/plan.md#record).
    pub red_first: bool,
    /// Whether a file tool or a shell command (a redirection, `tee` or heredoc)
    /// wrote `PLAN.md` before any `.rs` file: the run planned first (docs/plan.md#task-contract).
    pub plan_first: bool,
}

impl Counters {
    /// Reads a whole recorded stream. Lines that are not JSON objects with a
    /// `type` are skipped.
    pub fn from_stream(text: &str) -> Counters {
        Counters::from_stream_part(text, 1)
    }

    /// Reads a whole recorded stream of a run on `part`: on part 2, whose
    /// workspace starts from the rig's passing part 1 crate, a `cargo test`
    /// that passes before any has failed is a baseline and settles nothing
    /// (see [`StreamReader::for_part`]).
    pub fn from_stream_part(text: &str, part: u8) -> Counters {
        let mut reader = StreamReader::for_part(part);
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
    /// A `cargo test` has reported a failure before any reported a pass.
    saw_red: bool,
    /// A `cargo test` has reported a pass, so `red_first` is settled.
    saw_green: bool,
    /// A file tool has written `PLAN.md` or a `.rs` file, so `plan_first` is settled.
    write_settled: bool,
    /// Codex items already seen started, so a completed item counts as a call only once.
    codex_items: HashSet<String>,
    /// The puzzle part the run is on; 0 (the default) reads as part 1.
    part: u8,
}

/// Codex item types that are not tool calls: the rig's text, its thinking, its to-do list and
/// Codex's own warnings. Every other item (`command_execution`, `file_change`,
/// `mcp_tool_call`, `web_search` and any later tool) is a tool call.
const CODEX_NON_TOOLS: [&str; 4] = ["agent_message", "reasoning", "todo_list", "error"];

/// Is this Codex item a tool call?
pub(crate) fn is_codex_tool(item: &Value) -> bool {
    item.get("type").and_then(Value::as_str).is_some_and(|t| !CODEX_NON_TOOLS.contains(&t))
}

/// The file tools that write or edit a file: Claude Code's and pi's.
const WRITE_TOOLS: [&str; 6] = ["Write", "Edit", "MultiEdit", "NotebookEdit", "write", "edit"];

impl StreamReader {
    /// A reader for a run on `part`. Part 1 (and [`StreamReader::default`]) settles
    /// `red_first` at the first passing `cargo test`. On part 2 a pass before any
    /// failure is a baseline and settles nothing: the run is red-first when a
    /// failing or non-compiling `cargo test` is followed by one reporting
    /// `test result: ok` (B-46).
    pub fn for_part(part: u8) -> StreamReader {
        StreamReader { part, ..StreamReader::default() }
    }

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
            "turn_start" => self.counters.turns += 1,
            "tool_execution_start" => self.pi_tool_start(&event),
            "tool_execution_end" => self.pi_tool_end(&event),
            "message_end" => {
                if let Some(m) = message.filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant")) {
                    self.anonymous_tokens += pi_tokens(m);
                }
            }
            "turn.started" => self.counters.turns += 1,
            "turn.completed" => {
                if let Some(u) = event.get("usage") {
                    self.anonymous_tokens += ["input_tokens", "output_tokens"]
                        .iter()
                        .filter_map(|k| u.get(k).and_then(Value::as_u64))
                        .sum::<u64>();
                }
            }
            "item.started" => {
                if let Some(item) = event.get("item") {
                    self.codex_item(item, false);
                }
            }
            "item.completed" => {
                if let Some(item) = event.get("item") {
                    self.codex_item(item, true);
                }
            }
            _ => {}
        }
        self.counters.tokens = self.usage.values().sum::<u64>() + self.anonymous_tokens;
    }

    /// Settles `plan_first` at the first write of `PLAN.md` or a `.rs` file.
    fn file_write(&mut self, tool: Option<&str>, input: Option<&Value>) {
        if self.write_settled || !tool.is_some_and(|t| WRITE_TOOLS.contains(&t)) {
            return;
        }
        let Some(path) = input.and_then(|i| ["file_path", "path", "notebook_path"].iter().find_map(|k| i.get(k)?.as_str()))
        else {
            return;
        };
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        if name == crate::plan::PLAN_FILE {
            self.write_settled = true;
            self.counters.plan_first = true;
        } else if name.ends_with(".rs") {
            self.write_settled = true;
        }
    }

    /// Settles `plan_first` from the paths a write touches, in order.
    fn paths_written<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        for path in paths {
            if self.write_settled {
                return;
            }
            self.file_write(Some("write"), Some(&serde_json::json!({ "path": path })));
        }
    }

    /// A Codex item, at its start or its completion. A tool item counts as a call once, at
    /// whichever of the two comes first; a command's completion carries its output and exit
    /// code for `red_first` and the failed builds.
    fn codex_item(&mut self, item: &Value, completed: bool) {
        if !is_codex_tool(item) {
            return;
        }
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let first = id.is_empty() || self.codex_items.insert(id.clone());
        let kind = item.get("type").and_then(Value::as_str).unwrap_or_default();
        let command = item.get("command").and_then(Value::as_str).unwrap_or_default();
        if first {
            self.counters.tool_calls += 1;
            match kind {
                "command_execution" => {
                    if command.contains("cargo test") {
                        self.counters.test_runs += 1;
                    }
                    self.bash.insert(id.clone(), command.to_string());
                    self.shell_writes(command);
                }
                "file_change" => {
                    let paths: Vec<String> = item
                        .get("changes")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter(|c| c.get("kind").and_then(Value::as_str) != Some("delete"))
                        .filter_map(|c| c.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect();
                    self.paths_written(paths.iter().map(String::as_str));
                }
                _ => {}
            }
        }
        if !completed || kind != "command_execution" {
            return;
        }
        let Some(code) = item.get("exit_code").and_then(Value::as_i64) else { return };
        let failed = code != 0;
        let output = item.get("aggregated_output").and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() {
            // No id to tie the result to its command: read it from the item itself.
            self.bash.insert(String::new(), command.to_string());
        }
        self.test_outcome(&id, failed, output);
        let is_build = self.bash.get(&id).is_some_and(|c| c.contains("cargo build"));
        if failed && is_build && self.results.insert(id.clone()) {
            self.counters.failed_builds += 1;
        }
    }

    /// Settles `plan_first` from the files a shell command writes: Claude Code's `Bash`
    /// and pi's `bash` commands are read as Codex's are, for redirections, `tee` and
    /// heredocs (B-46).
    fn shell_writes(&mut self, command: &str) {
        let written = command_writes(command);
        self.paths_written(written.iter().map(String::as_str));
    }

    fn tool_use(&mut self, block: &Value) {
        self.counters.tool_calls += 1;
        self.file_write(block.get("name").and_then(Value::as_str), block.get("input"));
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
        self.shell_writes(command);
        if let Some(id) = block.get("id").and_then(Value::as_str) {
            self.bash.insert(id.to_string(), command.to_string());
        }
    }

    fn pi_tool_start(&mut self, event: &Map<String, Value>) {
        self.counters.tool_calls += 1;
        self.file_write(event.get("toolName").and_then(Value::as_str), event.get("args"));
        if event.get("toolName").and_then(Value::as_str) != Some("bash") {
            return;
        }
        let command = event
            .get("args")
            .and_then(|a| a.get("command"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if command.contains("cargo test") {
            self.counters.test_runs += 1;
        }
        self.shell_writes(command);
        if let Some(id) = event.get("toolCallId").and_then(Value::as_str) {
            self.bash.insert(id.to_string(), command.to_string());
        }
    }

    fn pi_tool_end(&mut self, event: &Map<String, Value>) {
        let Some(id) = event.get("toolCallId").and_then(Value::as_str) else { return };
        let failed = event.get("isError").and_then(Value::as_bool) == Some(true);
        self.test_outcome(id, failed, &text_of(event.get("result")));
        let is_build = self.bash.get(id).is_some_and(|c| c.contains("cargo build"));
        if failed && is_build && self.results.insert(id.to_string()) {
            self.counters.failed_builds += 1;
        }
    }

    fn tool_result(&mut self, block: &Value) {
        let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else { return };
        let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
        self.test_outcome(id, failed, &text_of(block.get("content")));
        let is_build = self.bash.get(id).is_some_and(|c| c.contains("cargo build"));
        if failed && is_build && self.results.insert(id.to_string()) {
            self.counters.failed_builds += 1;
        }
    }

    /// Folds the result of tool call `id` into `red_first` when the call was
    /// a `cargo test`: a pass settles it, and a failure or a compile error
    /// before the first pass makes the run red-first.
    fn test_outcome(&mut self, id: &str, is_error: bool, output: &str) {
        if self.saw_green || !self.bash.get(id).is_some_and(|c| c.contains("cargo test")) {
            return;
        }
        match test_report(is_error, output) {
            Some(true) if self.part == 2 && !self.saw_red => {}
            Some(true) => {
                self.saw_green = true;
                self.counters.red_first = self.saw_red;
            }
            Some(false) => self.saw_red = true,
            None => {}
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

/// The files a shell command writes with a redirect (`>`, `>>`) or `tee`, in order. The
/// bodies of here-documents are skipped, so a `>` inside written text is not a write.
pub(crate) fn command_writes(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut heredoc: Option<String> = None;
    for line in command.lines() {
        if let Some(end) = &heredoc {
            let l = line.trim().trim_end_matches(['"', '\'']);
            if l == end {
                heredoc = None;
            }
            continue;
        }
        let tokens = shell_words(line);
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i].as_str();
            if let Some(rest) = t.strip_prefix("<<") {
                if !rest.is_empty() {
                    heredoc = Some(rest.to_string());
                }
            } else if t.starts_with('>') || (t.len() > 1 && t.as_bytes()[0].is_ascii_digit() && t[1..].starts_with('>')) {
                let target = t.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('>').trim_start_matches('|');
                let target = if target.is_empty() {
                    i += 1;
                    tokens.get(i).map(String::as_str).unwrap_or_default()
                } else {
                    target
                };
                if !target.is_empty() && !target.starts_with('&') && target != "/dev/null" {
                    out.push(target.to_string());
                }
            } else if t == "tee" || t.ends_with("/tee") {
                for a in tokens[i + 1..].iter() {
                    if matches!(a.as_str(), "|" | ";" | "&&" | "||") {
                        break;
                    }
                    if !a.starts_with('-') {
                        out.push(a.clone());
                    }
                }
            }
            i += 1;
        }
    }
    out
}

/// A line split into words at whitespace, with quote marks dropped (so a command wrapped in
/// `bash -lc '...'` reads as its inner words) and the operators `>`, `>>`, `|`, `;` and
/// `<<` kept as words of their own where they touch another word. A here-document's
/// delimiter joins its `<<`.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().filter(|c| !matches!(c, '"' | '\'')).peekable();
    let flush = |cur: &mut String, words: &mut Vec<String>| {
        if !cur.is_empty() {
            words.push(std::mem::take(cur));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => flush(&mut cur, &mut words),
            ';' | '|' => {
                flush(&mut cur, &mut words);
                let mut op = c.to_string();
                if chars.peek() == Some(&c) {
                    op.push(c);
                    chars.next();
                }
                words.push(op);
            }
            '>' => {
                // Keep a file descriptor (`2>`) with its operator.
                if !cur.chars().all(|d| d.is_ascii_digit()) {
                    flush(&mut cur, &mut words);
                }
                cur.push('>');
                if chars.peek() == Some(&'>') {
                    cur.push('>');
                    chars.next();
                }
                flush(&mut cur, &mut words);
            }
            '<' if chars.peek() == Some(&'<') => {
                flush(&mut cur, &mut words);
                chars.next();
                cur.push_str("<<");
                if chars.peek() == Some(&'-') {
                    chars.next();
                }
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                while let Some(&d) = chars.peek() {
                    if d.is_whitespace() || matches!(d, ';' | '|' | '>' | '&' | ')') {
                        break;
                    }
                    cur.push(d);
                    chars.next();
                }
                flush(&mut cur, &mut words);
            }
            c => cur.push(c),
        }
    }
    flush(&mut cur, &mut words);
    words
}

/// Tokens of every type in a pi assistant message's `usage`.
fn pi_tokens(message: &Value) -> u64 {
    let Some(usage) = message.get("usage") else { return 0 };
    ["input", "output", "cacheRead", "cacheWrite"]
        .iter()
        .filter_map(|k| usage.get(k).and_then(Value::as_u64))
        .sum()
}

/// What a `cargo test`'s output reports: `Some(true)` for a pass,
/// `Some(false)` for a failing test or a compile error, `None` for neither.
fn test_report(is_error: bool, output: &str) -> Option<bool> {
    let red = output.contains("test result: FAILED")
        || output.contains("could not compile")
        || output.contains("error[E")
        || output.contains("error: test failed");
    if red || (is_error && !output.contains("test result: ok")) {
        Some(false)
    } else if output.contains("test result: ok") {
        Some(!is_error)
    } else {
        None
    }
}

/// The text of a tool result: a string, the text of each block of an array,
/// or the same under an object's `content`.
pub(crate) fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| match i {
                Value::String(s) => s.clone(),
                other => other
                    .get("text")
                    .and_then(Value::as_str)
                    .map_or_else(|| text_of(other.get("content")), str::to_string),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(Value::Object(o)) => text_of(o.get("content")),
        _ => String::new(),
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
    fn a_pi_build_that_fails_counts_once_and_a_failed_read_does_not() {
        let text = r#"{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"cargo build"}}
{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":true}
{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":true}
{"type":"tool_execution_start","toolCallId":"c2","toolName":"read","args":{"command":"cargo build"}}
{"type":"tool_execution_end","toolCallId":"c2","toolName":"read","isError":true}
{"type":"message_end","message":{"role":"user","usage":{"input":7}}}"#;
        let c = Counters::from_stream(text);
        assert_eq!((c.failed_builds, c.tool_calls, c.tokens), (1, 2, 0));
    }

    fn bash(id: &str, command: &str, output: &str, is_error: bool) -> String {
        let call = serde_json::json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":"Bash","input":{"command":command}}]}});
        let result = serde_json::json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":output,"is_error":is_error}]}});
        format!("{call}\n{result}\n")
    }

    const RED: &str = "test tests::one ... FAILED\ntest result: FAILED. 0 passed; 1 failed";
    const GREEN: &str = "test tests::one ... ok\ntest result: ok. 1 passed; 0 failed";
    const COMPILE: &str = "error[E0425]: cannot find function `solve`\nerror: could not compile `day05`";

    #[test]
    fn red_then_green_is_red_first() {
        let text = bash("a", "cargo test", RED, true) + &bash("b", "cargo test", GREEN, false);
        assert!(Counters::from_stream(&text).red_first);
        let text = bash("a", "cargo test --offline", COMPILE, true) + &bash("b", "cargo test", GREEN, false);
        assert!(Counters::from_stream(&text).red_first);
    }

    #[test]
    fn green_first_or_no_green_or_no_test_is_not_red_first() {
        let text =
            bash("a", "cargo test", GREEN, false) + &bash("b", "cargo test", RED, true) + &bash("c", "cargo test", GREEN, false);
        assert!(!Counters::from_stream(&text).red_first);
        assert!(!Counters::from_stream(&bash("a", "cargo test", RED, true)).red_first, "never green");
        assert!(!Counters::from_stream(&bash("a", "ls", "x", false)).red_first);
        let text = bash("a", "cargo build", COMPILE, true) + &bash("b", "cargo test", GREEN, false);
        assert!(!Counters::from_stream(&text).red_first, "a failed build is not a failed test");
    }

    #[test]
    fn a_tool_result_given_as_text_blocks_is_read() {
        let call = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t","name":"Bash","input":{"command":"cargo test"}}]}}"#;
        let red = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":[{"type":"text","text":"test result: FAILED. 0 passed"}]}]}}"#;
        let text = format!("{call}\n{red}\n{}", bash("g", "cargo test", GREEN, false));
        assert!(Counters::from_stream(&text).red_first);
    }

    #[test]
    fn a_pi_red_then_green_is_red_first() {
        let text = r#"{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"cargo test"}}
{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":true,"result":{"content":[{"type":"text","text":"test result: FAILED. 1 failed"}]}}
{"type":"tool_execution_start","toolCallId":"c2","toolName":"bash","args":{"command":"cargo test"}}
{"type":"tool_execution_end","toolCallId":"c2","toolName":"bash","isError":false,"result":{"content":[{"type":"text","text":"test result: ok. 1 passed"}]}}"#;
        assert!(Counters::from_stream(text).red_first);
    }

    fn write(id: &str, tool: &str, path: &str) -> String {
        serde_json::json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":tool,"input":{"file_path":path,"content":"x"}}]}}).to_string() + "\n"
    }

    fn pi_write(id: &str, tool: &str, path: &str) -> String {
        serde_json::json!({"type":"tool_execution_start","toolCallId":id,"toolName":tool,"args":{"path":path}}).to_string() + "\n"
    }

    #[test]
    fn plan_md_written_before_any_rs_file_is_plan_first() {
        assert!(Counters::from_stream(&(write("a", "Write", "/work/PLAN.md") + &write("b", "Write", "/work/d/src/main.rs"))).plan_first);
        assert!(Counters::from_stream(&(write("a", "Write", "notes.txt") + &write("b", "Write", "PLAN.md"))).plan_first);
        assert!(Counters::from_stream(&(pi_write("a", "write", "PLAN.md") + &pi_write("b", "edit", "d/src/main.rs"))).plan_first);
    }

    #[test]
    fn an_rs_file_first_or_no_plan_is_not_plan_first() {
        assert!(!Counters::from_stream(&(write("a", "Write", "/work/d/src/lib.rs") + &write("b", "Write", "/work/PLAN.md"))).plan_first);
        assert!(!Counters::from_stream(&(write("a", "Edit", "/work/d/src/lib.rs") + &write("b", "Write", "/work/PLAN.md"))).plan_first);
        assert!(!Counters::from_stream(&(pi_write("a", "write", "src/main.rs") + &pi_write("b", "write", "PLAN.md"))).plan_first);
        assert!(!Counters::from_stream(&write("a", "Write", "/work/d/src/main.rs")).plan_first);
        assert!(!Counters::from_stream(&write("a", "Read", "/work/PLAN.md")).plan_first, "reading is not writing");
        assert!(!Counters::from_stream(&write("a", "Write", "/work/OLDPLAN.md")).plan_first);
        assert!(!Counters::from_stream("").plan_first);
    }

    #[test]
    fn a_command_writes_the_files_it_redirects_to_or_tees() {
        assert_eq!(command_writes("cat > PLAN.md <<'EOF'\n> quoted.rs\nEOF"), ["PLAN.md"]);
        assert_eq!(command_writes("bash -lc 'printf x >>src/main.rs 2>&1'"), ["src/main.rs"]);
        assert_eq!(command_writes("echo hi | tee -a PLAN.md notes.txt"), ["PLAN.md", "notes.txt"]);
        assert_eq!(command_writes("cargo test 2>/dev/null >&2"), Vec::<String>::new());
        assert_eq!(command_writes("cat <<EOF > a.rs\nx > b.rs\nEOF\necho > c.txt"), ["a.rs", "c.txt"]);
    }

    #[test]
    fn a_codex_command_seen_only_at_its_completion_counts_once() {
        let done = r#"{"type":"item.completed","item":{"id":"x","type":"command_execution","command":"cargo build","aggregated_output":"error","exit_code":101}}"#;
        let c = Counters::from_stream(&format!("{done}\n{done}"));
        assert_eq!((c.tool_calls, c.failed_builds), (1, 1));
    }

    #[test]
    fn json_that_is_not_an_object_is_skipped() {
        let c = Counters::from_stream("{\"type\":\"user\"}\n[1,2]\n\"x\"\n{\"no\":\"type\"}");
        assert_eq!(c.last_event, "user");
    }
}
