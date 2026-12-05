//! The rig's `PLAN.md` as the record reads it (docs/plan.md#task-contract).
//!
//! The task contract asks each solver to write `PLAN.md` at the workspace
//! root before any code: YAML front matter with `principle`, `category` and
//! `cues`, a `Reasoning` section, and at the end a `Self-test` section. The
//! controller records whether the crate holds the file and its `Self-test`
//! section, and copies the principle and category into the run's row, with a
//! category outside [`CATEGORIES`] recorded as `other` beside the rig's word.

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
}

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
        PlanFacts { present: true, self_test: has_self_test(body), front_matter }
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
    body.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with('#') && t.trim_start_matches('#').trim().to_lowercase().starts_with("self-test")
    })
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
    fn part_two_fields_are_copied_for_part_two() {
        let text = OK.replace("cues:", "principle_part2: memo\ncategory_part2: dynamic programming\ncues:");
        let m = PlanFacts::parse(&text).row_fields(2);
        assert_eq!((m["principle_part2"].as_str(), m["category_part2"].as_str()), (Some("memo"), Some("dynamic programming")));
        assert_eq!(m["principle"], "bottom-k selection");
    }
}
