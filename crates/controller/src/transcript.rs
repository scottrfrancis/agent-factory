//! A run's stream rendered as `TRANSCRIPT.md` (docs/plan.md#record).
//!
//! The renderer reads the same event streams as [`crate::stream`]: Claude
//! Code's `stream-json` and pi's `json` mode. Each entry is numbered `T1`,
//! `T2` and on, so a decision record can point at it: the rig's text, its
//! thinking (an empty thinking block, as Claude Code records it, appears as
//! withheld), each tool call on one line with its tool and a short argument,
//! and each tool result cut to its first [`RESULT_LINES`] lines. Every body
//! line is quoted with `> `, so no line of a body can open an entry.

use serde_json::{Map, Value};

use crate::stream::text_of;

/// The file the controller writes at the root of the rig's crate.
pub const TRANSCRIPT_FILE: &str = "TRANSCRIPT.md";

/// How many lines of a tool result the transcript keeps.
pub const RESULT_LINES: usize = 20;

/// The longest tool-call argument kept, in characters.
const ARG_CHARS: usize = 120;

/// One numbered entry.
enum Entry {
    Text(String),
    Thinking(String),
    Call { tool: String, arg: String },
    Result { text: String, error: bool },
}

/// Renders a whole recorded stream. Lines that are not JSON events, and
/// events that carry no entry, add nothing.
pub fn render(stream: &str) -> String {
    let mut entries = Vec::new();
    for line in stream.lines() {
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line.trim()) else { continue };
        collect(&event, &mut entries);
    }
    let mut out = String::from("# Transcript\n");
    for (i, e) in entries.iter().enumerate() {
        out.push('\n');
        out.push_str(&format_entry(i + 1, e));
    }
    out
}

fn collect(event: &Map<String, Value>, out: &mut Vec<Entry>) {
    let Some(kind) = event.get("type").and_then(Value::as_str) else { return };
    let message = event.get("message");
    let blocks = message
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    match kind {
        // Claude Code: the assistant's text, thinking and tool calls.
        "assistant" => {
            for b in blocks {
                match b.get("type").and_then(Value::as_str) {
                    Some("text") => text(b, out),
                    Some("thinking") => thinking(b, out),
                    Some("redacted_thinking") => out.push(Entry::Thinking(String::new())),
                    Some("tool_use") => out.push(Entry::Call {
                        tool: str_of(b.get("name")).unwrap_or("tool").to_string(),
                        arg: short_arg(b.get("input")),
                    }),
                    _ => {}
                }
            }
        }
        // Claude Code: tool results come back in user events.
        "user" => {
            for b in blocks.iter().filter(|b| str_of(b.get("type")) == Some("tool_result")) {
                out.push(Entry::Result {
                    text: text_of(b.get("content")),
                    error: b.get("is_error").and_then(Value::as_bool) == Some(true),
                });
            }
        }
        // pi: an assistant message's thinking and text; its tool calls come
        // from the tool execution events.
        "message_end" => {
            if message.and_then(|m| str_of(m.get("role"))) != Some("assistant") {
                return;
            }
            for b in blocks {
                match b.get("type").and_then(Value::as_str) {
                    Some("text") => text(b, out),
                    Some("thinking") => thinking(b, out),
                    _ => {}
                }
            }
        }
        "tool_execution_start" => out.push(Entry::Call {
            tool: str_of(event.get("toolName")).unwrap_or("tool").to_string(),
            arg: short_arg(event.get("args")),
        }),
        "tool_execution_end" => out.push(Entry::Result {
            text: text_of(event.get("result")),
            error: event.get("isError").and_then(Value::as_bool) == Some(true),
        }),
        _ => {}
    }
}

fn str_of(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

fn text(block: &Value, out: &mut Vec<Entry>) {
    let t = str_of(block.get("text")).unwrap_or_default();
    if !t.trim().is_empty() {
        out.push(Entry::Text(t.to_string()));
    }
}

fn thinking(block: &Value, out: &mut Vec<Entry>) {
    out.push(Entry::Thinking(str_of(block.get("thinking")).unwrap_or_default().to_string()));
}

/// A tool call's short argument: the command, the path, the pattern or the
/// first string argument, else the arguments as compact JSON; on one line,
/// cut to [`ARG_CHARS`] characters.
fn short_arg(input: Option<&Value>) -> String {
    let Some(input) = input else { return String::new() };
    let keys = ["command", "file_path", "path", "notebook_path", "pattern", "url", "query", "description"];
    let picked = keys
        .iter()
        .find_map(|k| str_of(input.get(k)))
        .map(str::to_string)
        .or_else(|| input.as_object().and_then(|o| o.values().find_map(Value::as_str)).map(str::to_string))
        .unwrap_or_else(|| if input.is_null() { String::new() } else { input.to_string() });
    let one_line = picked.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() > ARG_CHARS {
        let cut: String = one_line.chars().take(ARG_CHARS).collect();
        format!("{cut}…")
    } else {
        one_line
    }
}

/// An inline code span that holds `s` whatever backticks it contains.
fn code_span(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut longest = 0;
    let mut run = 0;
    for c in s.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{s}{pad}{fence}")
}

fn quote(body: &str) -> String {
    body.lines().map(|l| if l.is_empty() { ">\n".to_string() } else { format!("> {l}\n") }).collect()
}

fn format_entry(n: usize, e: &Entry) -> String {
    match e {
        Entry::Text(t) => format!("**T{n}** text\n\n{}", quote(t)),
        Entry::Thinking(t) if t.trim().is_empty() => format!("**T{n}** thinking: withheld by the harness\n"),
        Entry::Thinking(t) => format!("**T{n}** thinking\n\n{}", quote(t)),
        Entry::Call { tool, arg } => format!("**T{n}** tool call: {} {}\n", code_span(tool), code_span(arg)),
        Entry::Result { text, error } => {
            let lines: Vec<&str> = text.lines().collect();
            let kept = lines.len().min(RESULT_LINES);
            let label = if *error { "tool result (error)" } else { "tool result" };
            let mut s = format!("**T{n}** {label}\n\n> ```text\n");
            for l in &lines[..kept] {
                s.push_str(&format!("> {}\n", l.replace("```", "ˋˋˋ")));
            }
            s.push_str("> ```\n");
            if lines.len() > kept {
                s.push_str(&format!(">\n> ({} more lines cut)\n", lines.len() - kept));
            }
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_line_that_looks_like_an_entry_is_quoted() {
        let s = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"T2 is next\nok"}]}}"#;
        let md = render(s);
        assert!(md.contains("> T2 is next"), "{md}");
        assert_eq!(md.lines().filter(|l| l.starts_with("**T")).count(), 1);
    }

    #[test]
    fn a_long_argument_is_cut_to_one_short_line() {
        let long = "x ".repeat(200);
        let arg = short_arg(Some(&serde_json::json!({"command": long})));
        assert!(arg.chars().count() <= ARG_CHARS + 1 && !arg.contains('\n'));
    }

    #[test]
    fn a_code_span_holds_backticks() {
        assert_eq!(code_span("a`b"), "``a`b``");
        assert_eq!(code_span("ls"), "`ls`");
    }

    #[test]
    fn pi_user_messages_and_tool_call_blocks_add_no_entry() {
        let s = r#"{"type":"message_end","message":{"role":"user","content":[{"type":"text","text":"prompt"}]}}
{"type":"message_end","message":{"role":"assistant","content":[{"type":"toolCall","name":"bash"}]}}"#;
        assert!(!render(s).contains("**T1**"));
    }
}
