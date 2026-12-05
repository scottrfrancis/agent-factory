//! The rig's `PLAN.md` as the record reads it (docs/plan.md#task-contract).
//!
//! The task contract asks each solver to write `PLAN.md` at the workspace
//! root before any code: YAML front matter with `principle`, `category` and
//! `cues`, a `Reasoning` section, and at the end a `Self-test` section. The
//! controller records whether the crate holds the file and its `Self-test`
//! section, and copies the principle and category into the run's row, with a
//! category outside [`CATEGORIES`] recorded as `other` beside the rig's word.
//!
//! `PLAN.md` is also the rig's running decision log: a `Decisions` section
//! with numbered entries `D1`, `D2` and on. The coverage check
//! ([`PlanFacts::missing`]) names each required part the plan lacks, and the
//! row records it as `plan_coverage_ok` and `plan_missing`.

use std::path::Path;

use serde_json::{Map, Value, json};

/// The plan's file name, at the workspace root.
pub const PLAN_FILE: &str = "PLAN.md";

/// The category list of the task contract, the reason catalog the finalizer
/// shares (docs/plan.md#task-contract).
pub const CATEGORIES: [&str; 16] = [
    "parsing",
    "simulation",
    "grid",
    "graph search",
    "shortest path",
    "dynamic programming",
    "combinatorics",
    "number theory",
    "geometry",
    "sorting and selection",
    "data structures",
    "string processing",
    "bit manipulation",
    "cycle detection",
    "constraint solving",
    "other",
];

/// What a `PLAN.md` holds, for the record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanFacts {
    pub present: bool,
    pub self_test: bool,
    /// The top-level `key: value` pairs of the front matter, when it has one.
    pub front_matter: Option<Vec<(String, String)>>,
    /// The front matter's `cues` holds a value or at least one list item.
    pub cues: bool,
    /// The body holds a `Reasoning` heading.
    pub reasoning: bool,
    /// The numbers of the entries under the `Decisions` heading.
    pub decisions: Vec<u64>,
}

/// The parts of a plan the coverage check names, in the order it names them.
pub const COVERAGE_PARTS: [&str; 7] =
    ["front_matter", "principle", "category", "cues", "reasoning", "decisions", "self_test"];

impl PlanFacts {
    /// Reads `PLAN.md` at the root of `ws`. A missing file, or one that is not
    /// a regular file, is no plan.
    pub fn read(ws: &Path) -> PlanFacts {
        let path = ws.join(PLAN_FILE);
        let regular = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file());
        match regular.then(|| std::fs::read_to_string(&path).ok()).flatten() {
            Some(text) => PlanFacts::parse(&text),
            None => PlanFacts::default(),
        }
    }

    /// Reads the text of a `PLAN.md`.
    pub fn parse(text: &str) -> PlanFacts {
        let (front_matter, body) = split_front_matter(text);
        let cues = front_matter.is_some() && has_cues(text);
        PlanFacts {
            present: true,
            self_test: has_self_test(body),
            front_matter,
            cues,
            reasoning: has_heading(body, "reasoning"),
            decisions: decision_entries(body),
        }
    }

    /// The coverage check: each required part the plan lacks, from
    /// [`COVERAGE_PARTS`]. No plan lacks every part.
    pub fn missing(&self) -> Vec<&'static str> {
        if !self.present {
            return COVERAGE_PARTS.to_vec();
        }
        let have = [
            self.front_matter.is_some(),
            self.get("principle").is_some(),
            self.get("category").is_some(),
            self.cues,
            self.reasoning,
            !self.decisions.is_empty(),
            self.self_test,
        ];
        COVERAGE_PARTS.iter().zip(have).filter(|(_, h)| !h).map(|(p, _)| *p).collect()
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.front_matter.as_ref()?.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
    }

    /// The row's fields: `plan_present`, `plan_self_test`, `plan_front_matter`,
    /// `principle`, `category` and `category_own`, and for part 2 the same
    /// three with `_part2`.
    pub fn row_fields(&self, part: u8) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("plan_present".into(), json!(self.present));
        m.insert("plan_self_test".into(), json!(self.present && self.self_test));
        let fm = self.present.then(|| if self.front_matter.is_some() { "present" } else { "missing" });
        m.insert("plan_front_matter".into(), json!(fm));
        let missing = self.missing();
        m.insert("plan_coverage_ok".into(), json!(missing.is_empty()));
        m.insert("plan_missing".into(), json!(missing));
        let mut suffixes = vec![""];
        if part == 2 {
            suffixes.push("_part2");
        }
        for s in suffixes {
            let (category, own) = classify(self.get(&format!("category{s}")));
            m.insert(format!("principle{s}"), json!(self.get(&format!("principle{s}"))));
            m.insert(format!("category{s}"), json!(category));
            m.insert(format!("category_own{s}"), json!(own));
        }
        m
    }
}

/// A category as recorded, and the rig's own word when it is outside the list.
fn classify(raw: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(raw) = raw else { return (None, None) };
    let norm = raw.trim().to_lowercase();
    if CATEGORIES.contains(&norm.as_str()) { (Some(norm), None) } else { ("other".to_string().into(), Some(raw.to_string())) }
}

/// Splits off YAML front matter: a first line `---` and a closing `---`.
pub(crate) fn split_front_matter(text: &str) -> (Option<Vec<(String, String)>>, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else {
        return (None, text);
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let pairs = rest[..offset].lines().filter_map(pair).collect();
            return (Some(pairs), &rest[offset + line.len()..]);
        }
        offset += line.len();
    }
    (None, text)
}

/// A top-level `key: value` line, with the value's quotes removed.
fn pair(line: &str) -> Option<(String, String)> {
    if line.starts_with([' ', '\t', '-', '#']) {
        return None;
    }
    let (k, v) = line.split_once(':')?;
    let v = v.trim();
    let v = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(v);
    Some((k.trim().to_string(), v.to_string()))
}

/// Does the body hold a Markdown heading that names the self-test?
fn has_self_test(body: &str) -> bool {
    has_heading(body, "self-test")
}

/// A Markdown heading's level and its lowercased text.
fn heading(line: &str) -> Option<(usize, String)> {
    let t = line.trim_start();
    let level = t.chars().take_while(|c| *c == '#').count();
    (level > 0).then(|| (level, t[level..].trim().to_lowercase()))
}

/// Does the body hold a heading whose text begins with `name`?
fn has_heading(body: &str, name: &str) -> bool {
    body.lines().filter_map(heading).any(|(_, h)| h.starts_with(name))
}

/// Does the front matter of `text` give `cues` a value or a list item?
fn has_cues(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().skip(1).take_while(|l| l.trim_end() != "---").peekable();
    while let Some(line) = lines.next() {
        let Some(v) = line.strip_prefix("cues:") else { continue };
        let v = v.trim();
        if !v.is_empty() && v != "[]" && v != "\"\"" && v != "''" {
            return true;
        }
        while let Some(next) = lines.next_if(|l| l.starts_with([' ', '\t', '-']) || l.trim().is_empty()) {
            if next.trim_start().strip_prefix('-').is_some_and(|i| !i.trim().is_empty()) {
                return true;
            }
        }
    }
    false
}

/// The decision number a log line begins with: `D<n>` after optional `#`,
/// `*`, `-` and spaces, not followed by a letter or digit.
fn decision_number(line: &str) -> Option<u64> {
    let t = line.trim_start_matches(['#', '*', '-', ' ', '\t']).strip_prefix('D')?;
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || t[digits.len()..].chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    digits.parse().ok()
}

/// The numbers of the entries in the `Decisions` section of a plan's body:
/// from a heading `Decisions` to the next heading at its level or above.
/// Fenced code blocks are skipped.
pub(crate) fn decision_entries(body: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut within: Option<usize> = None;
    let mut fenced = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some((level, text)) = heading(line) {
            if text.starts_with("decisions") {
                within = Some(level);
                continue;
            }
            if within.is_some_and(|l| level <= l) {
                within = None;
            }
        }
        if within.is_some()
            && let Some(n) = decision_number(line)
        {
            out.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "---\nprinciple: \"bottom-k selection\"\ncategory: Sorting and selection\ncues:\n  - \"smallest\"\n---\n\n## Reasoning\n\nx\n\n## Self-test\n\nran\n";

    #[test]
    fn front_matter_and_self_test_are_read() {
        let p = PlanFacts::parse(OK);
        assert!(p.present && p.self_test);
        let m = p.row_fields(1);
        assert_eq!(m["principle"], "bottom-k selection");
        assert_eq!(m["category"], "sorting and selection");
        assert_eq!(m["category_own"], Value::Null);
        assert_eq!(m["plan_front_matter"], "present");
        assert!(!m.contains_key("principle_part2"));
    }

    #[test]
    fn a_category_outside_the_list_is_other() {
        let m = PlanFacts::parse(&OK.replace("Sorting and selection", "astrology")).row_fields(1);
        assert_eq!((m["category"].as_str(), m["category_own"].as_str()), (Some("other"), Some("astrology")));
    }

    #[test]
    fn no_front_matter_or_no_file() {
        let m = PlanFacts::parse("# Plan\n\n### Self-test\n").row_fields(1);
        assert_eq!(m["plan_front_matter"], "missing");
        assert_eq!(m["plan_self_test"], true);
        assert_eq!(m["principle"], Value::Null);
        let m = PlanFacts::parse("---\nprinciple: x\n").row_fields(1);
        assert_eq!(m["plan_front_matter"], "missing", "an unclosed block is no front matter");
        let m = PlanFacts::default().row_fields(1);
        assert_eq!((m["plan_present"].as_bool(), m["plan_self_test"].as_bool()), (Some(false), Some(false)));
        assert_eq!(m["plan_front_matter"], Value::Null);
    }

    #[test]
    fn self_test_must_be_a_heading_after_the_front_matter() {
        assert!(!PlanFacts::parse("---\nprinciple: x\n---\nThe self-test comes later.\n").self_test);
        assert!(!PlanFacts::parse("---\n# Self-test\n---\nbody\n").self_test);
    }

    #[test]
    fn coverage_names_each_missing_part() {
        let full = OK.replace("## Self-test", "## Decisions\n\n- D1: chose a heap\n\n## Self-test");
        let p = PlanFacts::parse(&full);
        assert_eq!(p.missing(), Vec::<&str>::new());
        assert_eq!(p.decisions, vec![1]);
        let m = p.row_fields(1);
        assert_eq!(m["plan_coverage_ok"], true);
        assert_eq!(m["plan_missing"], json!([]));
        assert_eq!(PlanFacts::parse(OK).missing(), vec!["decisions"]);
        assert_eq!(PlanFacts::default().missing(), COVERAGE_PARTS.to_vec());
        assert_eq!(PlanFacts::parse("# Plan\n").missing(), COVERAGE_PARTS.to_vec());
        let no_cues = full.replace("cues:\n  - \"smallest\"\n", "cues:\n");
        assert_eq!(PlanFacts::parse(&no_cues).missing(), vec!["cues"]);
        let inline = full.replace("cues:\n  - \"smallest\"\n", "cues: [smallest]\n");
        assert_eq!(PlanFacts::parse(&inline).missing(), Vec::<&str>::new());
    }

    #[test]
    fn decision_entries_live_under_the_decisions_heading() {
        let body = "## Reasoning\n### D1: no\n## Decisions\n### D2: yes\n* **D3** also\nD4x no\n```\nD5\n```\n## Self-test\nD6\n";
        assert_eq!(decision_entries(body), vec![2, 3]);
    }

    #[test]
    fn part_two_fields_are_copied_for_part_two() {
        let text = OK.replace("cues:", "principle_part2: memo\ncategory_part2: dynamic programming\ncues:");
        let m = PlanFacts::parse(&text).row_fields(2);
        assert_eq!((m["principle_part2"].as_str(), m["category_part2"].as_str()), (Some("memo"), Some("dynamic programming")));
        assert_eq!(m["principle"], "bottom-k selection");
    }
}
