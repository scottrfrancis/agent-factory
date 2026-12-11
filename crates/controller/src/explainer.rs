//! The explainer (docs/plan.md#explainer).
//!
//! Once every rig's line on a part has ended, one seat that solved nothing
//! reads every rig's evidence and writes a decision record per rig
//! (`DECISION.md` in the rig's crate) and the part's section of the day's
//! chapter (`<year>/book/day-NN.md`). The explanation is rendered from
//! decision records whose every claim points at evidence, so the controller
//! never trusts the text: it runs two deterministic checks over it, the
//! pointer check ([`check_pointers`]) and the coverage check
//! ([`check_coverage`]), and records both in the run's row ([`row_fields`]).
//! The checks are acceptance tests over the seat's output, in the same spirit
//! as the validator's suite over a solver's binary.
//!
//! Everything here is a pure function of its inputs or of the data repo
//! checkout it is given; the binary wires the seat, the push and the clock.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::plan::{decision_entries, split_front_matter};

/// The explainer's proxy key when `[roles]` names none: `LITELLM_KEY_` and its role's name, as
/// `factory_core::rigs::default_key` names it (B-88).
pub const KEY_ENV: &str = "LITELLM_KEY_EXPLAINER";

/// The year whose data repo layout the prompt and the crate `README.md` name.
const YEAR: u16 = 2026;

/// The decision record's file name, in each rig's crate.
pub const DECISION_FILE: &str = "DECISION.md";

/// The headings every decision record holds, at any level.
pub const REQUIRED_SECTIONS: [&str; 8] = [
    PLAN_CHECK,
    DESIGN_PROBLEM,
    "Cues",
    "Design decisions",
    "Alternatives",
    "Departures",
    "Tests and self-test",
    "Limits",
];

/// The plan check's heading in a decision record (B-45).
pub const PLAN_CHECK: &str = "Plan check";

/// The design problem as the rig framed it, after the plan check (B-52).
pub const DESIGN_PROBLEM: &str = "Design problem";

/// The sections of a rig's `PLAN.md` that the plan check marks one by one.
pub const PLAN_SECTIONS: [&str; 5] = ["Approach", "Input", "Data structures", "Algorithm", "Edge cases"];

/// The plan check's counts in a run's row, in the order of the chapter's
/// plan-check table.
pub const PLAN_CHECK_FIELDS: [&str; 6] = [
    "plan_sections_followed",
    "plan_sections_departed",
    "plan_tests_found",
    "plan_tests_added",
    "plan_unreported_departures",
    "plan_gaps",
];

/// The front matter keys every decision record holds.
pub const REQUIRED_FIELDS: [&str; 3] = ["principle", "category", "catalog_version"];

/// The headings each part's section of a chapter holds, at any level (B-52):
/// the design problem the part poses, before the principle, and how the rigs'
/// designs differ, at the end.
pub const CHAPTER_SECTIONS: [&str; 2] = ["The design problem", "How the rigs differ"];

/// The least number of Mermaid diagrams in each part's section of a chapter.
pub const MIN_DIAGRAMS: usize = 2;

/// Where one rig's line on a part stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineState {
    Running,
    Passed,
    Failed,
}

/// Is the explainer due for a part? Once every rig's line has ended, passing
/// or failing, and only once. It reads no gate or result-comment state, so it
/// can never hold up a submission.
pub fn due(lines: &[LineState], already_started: bool) -> bool {
    !already_started && !lines.is_empty() && lines.iter().all(|l| *l != LineState::Running)
}

/// A rig's crate for a day, relative to the data repo root.
fn crate_rel(year: u16, rig: &str, day: u8) -> String {
    format!("{year}/rigs/{rig}/day-{day:02}")
}

/// The day's chapter, relative to the data repo root.
fn chapter_rel(year: u16, day: u8) -> String {
    format!("{year}/book/day-{day:02}.md")
}

/// The table of contents, relative to the data repo root.
fn toc_rel(year: u16) -> String {
    format!("{year}/book/README.md")
}

/// The explainer's prompt for one part.
pub fn prompt(day: u8, part: u8, rigs: &[&str]) -> String {
    prompt_in(&YEAR.to_string(), day, part, rigs)
}

/// The explainer's prompt for one part whose crates and book sit under
/// `root`: `2026` for the event, or `dryrun/YYYY` for a dry run, so a dry
/// run's explanation stays beside its crates.
pub fn prompt_in(root: &str, day: u8, part: u8, rigs: &[&str]) -> String {
    let chapter = format!("{root}/book/day-{day:02}.md");
    let toc = format!("{root}/book/README.md");
    let mut p = format!(
        "You are the explainer for day {day}, Part {part}. You solved nothing on this part. You read the evidence \
         of every rig's line and write the text, and every claim you make points at that evidence.\n\n\
         ## Evidence\n\nFor each rig, read its crate. Its `PLAN.md` is the rig's design document, written before \
         any code: the front matter with `principle` and `category`, the approach, the input, the data \
         structures, the algorithm and its cost, the edge cases, the tests it planned, and at the end its \
         `Self-test` section. The plan states the design, not why the rig chose it. Reconstruct the why from the \
         evidence: the design in `PLAN.md`, the transcript, the code and tests, and the suite's result and \
         self-test. Where the code or the transcript departs from the design, the decision record says so.\n\n"
    );
    for rig in rigs {
        let c = format!("{root}/rigs/{rig}/day-{day:02}");
        p.push_str(&format!(
            "- {rig}: `{c}/TRANSCRIPT.md`, `{c}/PLAN.md`, the code and tests under `{c}/`; write `{c}/{DECISION_FILE}`.\n"
        ));
    }
    p.push_str(&format!(
        "\n## The decision record\n\n\
         Write one decision record per rig, `{DECISION_FILE}` in that rig's crate. Its YAML front matter holds \
         `principle` (the general principle the design rests on), `category` (from the category list of the task \
         contract, the reason catalog) and `catalog_version`; for Part 2, also `principle_part2` and \
         `category_part2`.\n\n\
         The body opens with a `Plan check` heading. Read the rig's `PLAN.md` first, then hold its code, its \
         tests, its self-test and its transcript against it, section by section. Under `Plan check`, write these \
         sub-headings, each followed by `- ` bullets:\n\n\
         - `Sections`: one bullet per section of the plan, `{sections}`, marked `followed`, `departed` or \
         `not done`, each with a pointer to the plan and one to the code, such as `PLAN.md:12` and \
         `day01/src/main.rs:30`. `Algorithm` covers its cost too.\n\
         - `Planned tests`: one bullet per test the plan lists, marked `found` or `not found`, with its result and \
         a pointer to it.\n\
         - `Added tests`: one bullet per test the build added that the plan did not list, with its result.\n\
         - `Departures`: each departure the build's `Self-test` section reports, as a bullet beginning \
         `Reported:`, beside each departure the check finds, with any the build left unreported as a bullet \
         beginning `Unreported:`, each with its pointers.\n\
         - `Gaps`: one bullet per gap in the plan, a choice the builder had to make that the plan left open.\n\n\
         After the plan check comes the heading `{DESIGN_PROBLEM}`: the problem as this rig framed it, from its plan \
         and its transcript, with the forces it named, such as the input's size, the cost that rules out the \
         obvious approach and the cases the examples leave out, and the options it saw, each with its pointer.\n\n\
         After the design problem, the body has these headings: `Cues` (what the rig took from the puzzle), \
         `Design decisions`, `Alternatives` (what it weighed and why it set them aside), `Departures` (where its \
         work left its PLAN.md), `Tests and self-test` (with their results) and `Limits` (what the evidence does \
         not show, such as reasoning a transcript withheld).\n\n\
         Every claim carries a pointer to its evidence, in backticks: a line of that rig's design, such as \
         `PLAN.md:12`, a transcript entry of that rig such as `T42`, or a `file:line` in its crate such as \
         `src/main.rs:12`. The controller checks every pointer and every link; one that does not resolve fails the \
         record. Reconstruct each reason from what the evidence shows the rig read, tried, wrote and tested, and \
         list under `Limits` any reason the evidence does not show, rather than guess.\n\n\
         ## The chapter\n\n\
         Write the `Part {part}` section of `{chapter}` from the decision records alone, like a computer-science \
         textbook, and never quote the puzzle. Open the section with the heading `{problem}`: the problem the \
         part poses to any designer, its forces, the realistic designs with their costs, and what decides between \
         them. Then teach the principle in general: what it is, a small worked example and its cost. After that, \
         show how the puzzle poses the principle, and present each rig's design as a worked variation drawn from \
         its plan: its data structures, its algorithm and cost, and the run's lines of code, tokens, time and \
         result, side by side in a table. Set the rigs' plan checks side by side in one more table: sections \
         followed and departed, planned tests found, tests added beyond the plan, unreported departures and gaps. \
         Cross-reference earlier chapters that share the principle or the category, with relative links.\n\n\
         Diagrams carry as much of the explanation as they can: put at least {MIN_DIAGRAMS} ```mermaid diagram \
         blocks in the section, for the algorithm's steps or states, the data structures, and the path from input \
         to answer.\n\n\
         Close the section with the heading `{differ}`: where the rigs read the puzzle differently, where their \
         designs split and at which decision, the cue in the puzzle or the plan each rig took, what the split cost \
         or bought in time, tokens, lines of code and correctness, and which differences trace to the harness or \
         the model.\n",
        sections = PLAN_SECTIONS.join("`, `"),
        problem = CHAPTER_SECTIONS[0],
        differ = CHAPTER_SECTIONS[1],
    ));
    if part == 2 {
        p.push_str(&format!(
            "\nThis is Part 2: keep the Part 1 section, and add a Part 2 section that shows how the second part \
             extended the principle and how each rig changed its design, with its own diagrams and its own `{}` and \
             `{}` headings.\n",
            CHAPTER_SECTIONS[0], CHAPTER_SECTIONS[1]
        ));
    }
    p.push_str(&format!(
        "\nFinally, list the chapter in `{toc}`, the table of contents, by day and under its category.\n"
    ));
    p
}

/// Lines outside fenced code blocks, with their text.
fn prose_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut fenced = false;
    text.lines().filter(move |l| {
        if l.trim_start().starts_with("```") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// The inline code spans of a Markdown text, outside fenced blocks.
fn code_spans(text: &str) -> Vec<&str> {
    prose_lines(text).flat_map(|l| l.split('`').skip(1).step_by(2)).collect()
}

/// The relative link targets of a Markdown text, outside fenced blocks and
/// inline code, with any `#fragment` dropped. External links and bare anchors
/// are left out.
fn relative_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in prose_lines(text) {
        let prose: String = line.split('`').step_by(2).collect::<Vec<_>>().join(" ");
        let mut rest = prose.as_str();
        while let Some(i) = rest.find("](") {
            rest = &rest[i + 2..];
            let Some(end) = rest.find(')') else { break };
            let raw = rest[..end].trim();
            rest = &rest[end..];
            let raw = raw.strip_prefix('<').and_then(|s| s.split_once('>')).map_or(raw, |(t, _)| t);
            // A title after the target, `[a](x.md "title")`, is not part of it.
            let target = raw.split(" \"").next().unwrap_or("").trim();
            if target.is_empty() || target.starts_with('#') || target.contains("://") || target.starts_with("mailto:") {
                continue;
            }
            let path = target.split('#').next().unwrap_or("");
            if !path.is_empty() {
                out.push(path.to_string());
            }
        }
    }
    out
}

/// The entry numbers of a transcript: lines that begin with `T<n>` after
/// optional `#`, `*`, `[` and spaces.
fn transcript_entries(text: &str) -> BTreeSet<u64> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim_start_matches(['#', '*', '[', ' ']).strip_prefix('T')?;
            let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
            let after = t[digits.len()..].chars().next();
            if digits.is_empty() || after.is_some_and(|c| c.is_alphanumeric()) {
                return None;
            }
            digits.parse().ok()
        })
        .collect()
}

/// A pointer as written in a decision record.
#[derive(Debug, PartialEq, Eq)]
enum Pointer<'a> {
    Entry(u64),
    /// A numbered entry `D<n>` of the rig's `PLAN.md` decision log.
    Decision(u64),
    /// A file in the crate and a 1-based line, or an inclusive range of lines.
    Line(&'a str, usize, usize),
}

fn parse_pointer(span: &str) -> Option<Pointer<'_>> {
    let span = span.trim();
    if let Some(n) = span.strip_prefix('T')
        && !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit())
    {
        return n.parse().ok().map(Pointer::Entry);
    }
    if let Some(n) = span.strip_prefix('D')
        && !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit())
    {
        return n.parse().ok().map(Pointer::Decision);
    }
    let (file, lines) = span.rsplit_once(':')?;
    if file.is_empty() || file.contains(char::is_whitespace) {
        return None;
    }
    let (a, b) = lines.split_once('-').unwrap_or((lines, lines));
    let num = |s: &str| (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).then(|| s.parse::<usize>().ok()).flatten();
    Some(Pointer::Line(file, num(a)?, num(b)?))
}

/// Joins a relative path onto `base`, refusing an absolute path or one that
/// climbs above `root`.
fn resolve(root: &Path, base: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    let mut parts: Vec<_> = base.strip_prefix(root).ok()?.components().collect();
    for c in rel.components() {
        match c {
            Component::Normal(_) => parts.push(c),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.iter().fold(root.to_path_buf(), |p, c| p.join(c)))
}

/// Checks the relative links of `text`, a file at `file_rel` under `root`.
fn check_links(root: &Path, file_rel: &str, text: &str, problems: &mut Vec<String>) {
    let base = root.join(file_rel);
    let dir = base.parent().unwrap_or(root);
    for link in relative_links(text) {
        if !resolve(root, dir, &link).is_some_and(|p| p.exists()) {
            problems.push(format!("{file_rel}: the link to {link} does not resolve"));
        }
    }
}

/// The pointer check: every transcript entry, `file:line` (such as
/// `PLAN.md:12`) and decision number (such as `D3`, an entry of the
/// `Decisions` log in the rig's own `PLAN.md`) cited in each rig's decision
/// record exists in that rig's crate, and every relative link
/// in the records and the day's chapter resolves. An empty vector is a pass.
pub fn check_pointers(root: &Path, year: u16, day: u8, rigs: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    for rig in rigs {
        let crate_r = crate_rel(year, rig, day);
        let crate_dir = root.join(&crate_r);
        let record_rel = format!("{crate_r}/{DECISION_FILE}");
        let Ok(record) = std::fs::read_to_string(root.join(&record_rel)) else {
            problems.push(format!("{rig}: no decision record at {record_rel}"));
            continue;
        };
        let transcript_rel = format!("{crate_r}/{}", crate::transcript::TRANSCRIPT_FILE);
        let entries = std::fs::read_to_string(root.join(&transcript_rel)).map(|t| transcript_entries(&t)).ok();
        let plan_rel = format!("{crate_r}/{}", crate::plan::PLAN_FILE);
        let decisions = std::fs::read_to_string(root.join(&plan_rel))
            .ok()
            .map(|t| crate::plan::decision_entries(split_front_matter(&t).1).into_iter().collect::<BTreeSet<u64>>());
        for span in code_spans(&record) {
            match parse_pointer(span) {
                Some(Pointer::Entry(n)) => match &entries {
                    None => problems.push(format!("{rig}: {record_rel} cites `{span}`, but {transcript_rel} is missing")),
                    Some(e) if !e.contains(&n) => {
                        problems.push(format!("{rig}: {record_rel} cites `{span}`, which is not an entry of {transcript_rel}"))
                    }
                    Some(_) => {}
                },
                Some(Pointer::Decision(n)) => match &decisions {
                    None => problems.push(format!("{rig}: {record_rel} cites `{span}`, but {plan_rel} is missing")),
                    Some(d) if !d.contains(&n) => problems
                        .push(format!("{rig}: {record_rel} cites `{span}`, which is not an entry of the Decisions log in {plan_rel}")),
                    Some(_) => {}
                },
                Some(Pointer::Line(file, a, b)) => {
                    let count = resolve(root, &crate_dir, file)
                        .filter(|p| p.is_file())
                        .and_then(|p| std::fs::read_to_string(p).ok())
                        .map(|t| t.lines().count());
                    match count {
                        None => problems.push(format!("{rig}: {record_rel} cites `{span}`, but {file} is not in the crate")),
                        Some(n) if a == 0 || a > b || b > n => {
                            problems.push(format!("{rig}: {record_rel} cites `{span}`, but {file} has {n} lines"))
                        }
                        Some(_) => {}
                    }
                }
                None => {}
            }
        }
        check_links(root, &record_rel, &record, &mut problems);
    }
    let chapter = chapter_rel(year, day);
    match std::fs::read_to_string(root.join(&chapter)) {
        Ok(text) => check_links(root, &chapter, &text, &mut problems),
        Err(_) => problems.push(format!("no chapter at {chapter}")),
    }
    problems
}

/// The text of a Markdown heading line, outside fences, or `None`.
fn heading(line: &str) -> Option<&str> {
    let t = line.trim_start();
    t.starts_with('#').then(|| t.trim_start_matches('#').trim().trim_end_matches('#').trim())
}

/// The part number a heading names, for headings `Part N` or `Part N: ...`.
fn part_heading(text: &str) -> Option<u8> {
    let rest = text.strip_prefix("Part ").or_else(|| text.strip_prefix("part "))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = rest[digits.len()..].chars().next();
    if after.is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    digits.parse().ok()
}

/// The Mermaid blocks in each `Part N` section of a chapter.
fn diagrams_by_part(text: &str) -> BTreeMap<u8, usize> {
    let mut out = BTreeMap::new();
    let mut current: Option<u8> = None;
    let mut fenced = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            if !fenced
                && t.trim_start_matches('`').trim().eq_ignore_ascii_case("mermaid")
                && let Some(p) = current
            {
                *out.entry(p).or_insert(0) += 1;
            }
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(p) = heading(line).and_then(part_heading) {
            current = Some(p);
            out.entry(p).or_insert(0);
        }
    }
    out
}

/// The headings in each `Part N` section of a chapter, in lower case and
/// outside fences, other than the `Part N` headings themselves.
fn headings_by_part(text: &str) -> BTreeMap<u8, Vec<String>> {
    let mut out: BTreeMap<u8, Vec<String>> = BTreeMap::new();
    let mut current = None;
    for h in prose_lines(text).filter_map(heading) {
        if let Some(p) = part_heading(h) {
            current = Some(p);
            out.entry(p).or_default();
        } else if let Some(p) = current {
            out.entry(p).or_default().push(h.to_lowercase());
        }
    }
    out
}

/// Does the plan check apply to a rig's `PLAN.md`? It holds the work against
/// a design document written under the plain contract (B-43). A crate with no
/// `PLAN.md` has nothing to check against, and a plan that keeps B-38's
/// decision log was written under the earlier contract, before the plan
/// check (B-45), so its record is not asked for one.
pub fn plan_check_applies(plan: &str) -> bool {
    decision_entries(split_front_matter(plan).1).is_empty()
}

/// The coverage check: each rig's decision record holds every required
/// section and front matter field, and the chapter has a `Part N` section for
/// each part up to `part`, each with at least two Mermaid diagrams and its own
/// [`CHAPTER_SECTIONS`] headings. An empty vector is a pass.
pub fn check_coverage(root: &Path, year: u16, day: u8, part: u8, rigs: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    for rig in rigs {
        let record_rel = format!("{}/{DECISION_FILE}", crate_rel(year, rig, day));
        let Ok(record) = std::fs::read_to_string(root.join(&record_rel)) else {
            problems.push(format!("{rig}: no decision record at {record_rel}"));
            continue;
        };
        let (front, body) = split_front_matter(&record);
        match &front {
            None => problems.push(format!("{rig}: {record_rel} has no front matter")),
            Some(pairs) => {
                for field in REQUIRED_FIELDS {
                    if !pairs.iter().any(|(k, v)| k == field && !v.is_empty()) {
                        problems.push(format!("{rig}: {record_rel} lacks the front matter field {field}"));
                    }
                }
            }
        }
        let headings: Vec<String> = prose_lines(body).filter_map(heading).map(str::to_lowercase).collect();
        let needs_plan_check = std::fs::read_to_string(root.join(crate_rel(year, rig, day)).join("PLAN.md"))
            .is_ok_and(|plan| plan_check_applies(&plan));
        for section in REQUIRED_SECTIONS {
            if section == PLAN_CHECK && !needs_plan_check {
                continue;
            }
            if !headings.iter().any(|h| *h == section.to_lowercase()) {
                problems.push(format!("{rig}: {record_rel} lacks the section {section}"));
            }
        }
    }
    let chapter = chapter_rel(year, day);
    match std::fs::read_to_string(root.join(&chapter)) {
        Err(_) => problems.push(format!("no chapter at {chapter}")),
        Ok(text) => {
            let counts = diagrams_by_part(&text);
            let headings = headings_by_part(&text);
            for p in 1..=part {
                match counts.get(&p) {
                    None => problems.push(format!("{chapter} has no Part {p} section")),
                    Some(&n) if n < MIN_DIAGRAMS => problems.push(format!(
                        "{chapter}: Part {p} holds {n} mermaid diagrams, fewer than {MIN_DIAGRAMS}"
                    )),
                    Some(_) => {}
                }
                let Some(found) = headings.get(&p) else { continue };
                for section in CHAPTER_SECTIONS {
                    if !found.iter().any(|h| *h == section.to_lowercase()) {
                        problems.push(format!("{chapter}: Part {p} lacks the heading {section}"));
                    }
                }
            }
        }
    }
    problems
}

/// The decision record's fields for the run's row: the explainer's reading of
/// the principle and category, beside the rig's own from `PLAN.md`, and the
/// results of both checks.
pub fn row_fields(decision: &str, part: u8, pointers_ok: bool, coverage_ok: bool) -> Map<String, Value> {
    let front = split_front_matter(decision).0.unwrap_or_default();
    let get = |key: &str| front.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
    let mut m = Map::new();
    let mut suffixes = vec![""];
    if part == 2 {
        suffixes.push("_part2");
    }
    for s in suffixes {
        m.insert(format!("decision_principle{s}"), json!(get(&format!("principle{s}"))));
        m.insert(format!("decision_category{s}"), json!(get(&format!("category{s}"))));
    }
    m.insert("decision_pointers_ok".into(), json!(pointers_ok));
    m.insert("decision_coverage_ok".into(), json!(coverage_ok));
    m
}

/// The heading level of a Markdown heading line, `## x` is 2.
fn heading_level(line: &str) -> usize {
    line.trim_start().chars().take_while(|c| *c == '#').count()
}

/// Whether a plan-check bullet names nothing: its text, after an optional
/// `Reported:` or `Unreported:` prefix (any case), begins with `none` (any
/// case), as in `None.` or `Unreported: none found.` (B-46).
fn names_nothing(bullet: &str) -> bool {
    let b = bullet.trim().to_lowercase();
    let rest = ["reported:", "unreported:"].iter().find_map(|p| b.strip_prefix(p)).map_or(b.as_str(), str::trim_start);
    rest.starts_with("none")
}

/// The `- ` bullets under each sub-heading of a decision record's
/// `Plan check`, keyed by the sub-heading in lower case. The plan check runs
/// from its heading to the next heading at its level or above; a bullet
/// belongs to the nearest sub-heading above it. A bullet that names nothing
/// (see [`names_nothing`]) is left out, under every sub-heading.
fn plan_check_bullets(decision: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut level: Option<usize> = None;
    let mut current: Option<String> = None;
    for line in prose_lines(decision) {
        if let Some(h) = heading(line) {
            let n = heading_level(line);
            match level {
                None if h.eq_ignore_ascii_case(PLAN_CHECK) => level = Some(n),
                Some(l) if n <= l => break,
                Some(_) => current = Some(h.to_lowercase()),
                None => {}
            }
            continue;
        }
        if level.is_none() {
            continue;
        }
        if let (Some(sub), Some(bullet)) = (&current, line.trim_start().strip_prefix("- ")) {
            if names_nothing(bullet) {
                continue;
            }
            out.entry(sub.clone()).or_default().push(bullet.trim().to_string());
        }
    }
    out
}

/// The plan check's counts, read from a decision record into the run's row:
/// sections followed and departed, planned tests found, tests added beyond
/// the plan, unreported departures and gaps. A record without a plan check
/// counts zero in each.
pub fn plan_check_fields(decision: &str) -> Map<String, Value> {
    let bullets = plan_check_bullets(decision);
    let under = |sub: &str| bullets.get(sub).map(Vec::as_slice).unwrap_or_default();
    let lower = |s: &String| s.to_lowercase();
    let sections: Vec<String> = under("sections").iter().map(lower).collect();
    let departed = sections.iter().filter(|b| !b.contains("not done") && b.contains("departed")).count();
    let followed = sections.iter().filter(|b| !b.contains("not done") && !b.contains("departed") && b.contains("followed")).count();
    let found = under("planned tests").iter().map(lower).filter(|b| !b.contains("not found")).count();
    let unreported = under("departures").iter().map(lower).filter(|b| b.starts_with("unreported")).count();
    let counts = [followed, departed, found, under("added tests").len(), unreported, under("gaps").len()];
    PLAN_CHECK_FIELDS.iter().zip(counts).map(|(k, n)| (k.to_string(), json!(n))).collect()
}

/// The chapter's plan-check table: one row per rig with its plan check's
/// counts, from `(rig, decision record)` pairs. A rig whose record holds no
/// plan check still has a row, of zeros.
pub fn plan_check_table(rigs: &[(&str, &str)]) -> String {
    let mut t = String::from(
        "| Rig | Sections followed | Sections departed | Planned tests found | Tests added | Unreported departures | Gaps |\n\
         |---|---:|---:|---:|---:|---:|---:|\n",
    );
    for (rig, decision) in rigs {
        let m = plan_check_fields(decision);
        let cells: Vec<String> = PLAN_CHECK_FIELDS.iter().map(|k| m.get(*k).map_or("0".into(), Value::to_string)).collect();
        t.push_str(&format!("| {rig} | {} |\n", cells.join(" | ")));
    }
    t
}

/// The chapter with the rigs' plan-check table at the end of its `Part N`
/// section, under a heading `Plan check, Part N`. A chapter that already
/// holds that heading, or has no `Part N` section, is returned unchanged.
pub fn with_plan_check_table(chapter: &str, part: u8, rigs: &[(&str, &str)]) -> String {
    let title = format!("{PLAN_CHECK}, Part {part}");
    let lines: Vec<&str> = chapter.lines().collect();
    let mut fenced = false;
    let (mut start, mut end) = (None, lines.len());
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let Some(h) = heading(line) else { continue };
        if h.eq_ignore_ascii_case(&title) {
            return chapter.to_string();
        }
        match (start, part_heading(h)) {
            (None, Some(p)) if p == part => start = Some(i),
            (Some(_), Some(p)) if p != part => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    let Some(start) = start else { return chapter.to_string() };
    let level = "#".repeat(heading_level(lines[start]) + 1);
    let mut before = lines[..end].join("\n").trim_end().to_string();
    before.push_str(&format!("\n\n{level} {title}\n\n{}", plan_check_table(rigs)));
    if end < lines.len() {
        before.push('\n');
        before.push_str(&lines[end..].join("\n"));
        before.push('\n');
    }
    before
}

const BY_DAY: &str = "## By day";
const BY_CATEGORY: &str = "## By category";

/// The day a table-of-contents entry links to, from its `day-NN.md`.
fn entry_day(line: &str) -> Option<u8> {
    let i = line.find("](day-")?;
    let rest = &line[i + 6..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    rest[digits.len()..].starts_with(".md").then(|| digits.parse().ok()).flatten()
}

/// Adds a chapter to the table of contents: listed once by day, and once
/// under a heading for each of its categories. Adding the same day again
/// changes nothing; a new title for a day replaces the old one.
pub fn add_to_toc(toc: &str, day: u8, title: &str, categories: &[&str]) -> String {
    enum At {
        Preamble,
        ByDay,
        Category(Option<String>),
    }
    let mut preamble = Vec::new();
    let mut by_day: BTreeMap<u8, String> = BTreeMap::new();
    let mut by_cat: BTreeMap<String, BTreeMap<u8, String>> = BTreeMap::new();
    let mut at = At::Preamble;
    for line in toc.lines() {
        if line.trim_end() == BY_DAY {
            at = At::ByDay;
            continue;
        }
        if line.trim_end() == BY_CATEGORY {
            at = At::Category(None);
            continue;
        }
        match &mut at {
            At::Preamble => preamble.push(line),
            At::ByDay => {
                if let Some(d) = entry_day(line) {
                    by_day.insert(d, line.to_string());
                }
            }
            At::Category(cat) => {
                if let Some(name) = line.strip_prefix("### ") {
                    let name = name.trim().to_string();
                    by_cat.entry(name.clone()).or_default();
                    *cat = Some(name);
                } else if let (Some(c), Some(d)) = (cat.as_ref(), entry_day(line)) {
                    by_cat.entry(c.clone()).or_default().insert(d, line.to_string());
                }
            }
        }
    }
    let entry = format!("- [Day {day}: {title}](day-{day:02}.md)");
    by_day.insert(day, entry.clone());
    for c in categories {
        let c = c.trim().to_lowercase();
        if !c.is_empty() {
            by_cat.entry(c).or_default().insert(day, entry.clone());
        }
    }

    let mut out = preamble.join("\n").trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(BY_DAY);
    out.push_str("\n\n");
    for line in by_day.values() {
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(BY_CATEGORY);
    out.push('\n');
    for (cat, days) in &by_cat {
        out.push_str(&format!("\n### {cat}\n\n"));
        for line in days.values() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The paths, relative to the data repo root, that go to `main`: each rig's
/// decision record and crate `README.md`, then the chapter and the table of
/// contents.
pub fn publish_paths(year: u16, day: u8, rigs: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for rig in rigs {
        let c = crate_rel(year, rig, day);
        out.push(format!("{c}/{DECISION_FILE}"));
        out.push(format!("{c}/README.md"));
    }
    out.push(chapter_rel(year, day));
    out.push(toc_rel(year));
    out
}

/// A rig's crate `README.md`: the way from the crate's file list to the
/// decision record and the day's chapter. It quotes nothing of the puzzle.
pub fn crate_readme(rig: &str, day: u8) -> String {
    // The crate is `<year>/rigs/<rig>/day-NN`, three levels below `<year>`.
    format!(
        "# {rig}, day {day}\n\n\
         - [Decision record](DECISION.md): what this rig did on the day, with a pointer to the evidence for each claim.\n\
         - [The day's chapter](../../../book/day-{day:02}.md): the principle, and this rig's design beside the others'.\n"
    )
}

/// The explainer's rig name in the run record.
pub const RIG: &str = "explainer";

/// The one harness the explainer's runner starts: it builds a Claude Code command line
/// ([`container_command`]) until B-90 runs the explainer through the shared runner.
pub const HARNESS: &str = "claude-code";

/// The explainer run's record row (B-46): the explainer role's `rig`, its class's harness and
/// model (B-88), filled from its own stream and priced from the proxy config like any Claude
/// Code row.
pub fn run_row(rig: &factory_core::Rig, prices: &crate::usage::Prices, ctx: &crate::usage::RunContext, stream: &str) -> Result<factory_core::RunRecord, crate::error::Error> {
    crate::usage::run_row(rig, prices, &ctx_for(ctx, stream), stream)
}

/// The explainer's row as [`run_row`] fills it, with a cost of 0.0, for a
/// caller that cannot price the run (see [`crate::usage::unpriced_row`]).
pub fn unpriced_row(rig: &factory_core::Rig, ctx: &crate::usage::RunContext, stream: &str) -> Result<factory_core::RunRecord, crate::error::Error> {
    crate::usage::unpriced_row(rig, &ctx_for(ctx, stream), stream).map(|(row, _, _)| row)
}

/// The context with role `explainer`, and the version from the stream's
/// init event when the caller gave none.
fn ctx_for(ctx: &crate::usage::RunContext, stream: &str) -> crate::usage::RunContext {
    let mut ctx = ctx.clone();
    ctx.role = RIG.to_string();
    if ctx.harness_version.is_empty() {
        ctx.harness_version = crate::usage::harness_version(HARNESS, stream, None);
    }
    ctx
}

/// Where the rigs' evidence is mounted in the explainer's container, read-only.
pub const EVIDENCE_DIR: &str = "/evidence";

/// Where the explainer writes its files, the one writable mount.
pub const OUT_DIR: &str = "/out";

/// What the program adds to [`prompt_in`]: where the evidence and the output
/// directory sit in the container.
pub fn mounts_note() -> String {
    format!(
        "\n## Where the files are\n\nThe data repo's files named above are under `{EVIDENCE_DIR}`, read-only, at the \
         same paths; any chapter and table of contents already in the book are there too. Write every file you are \
         asked for under `{OUT_DIR}`, at the same path, such as `{OUT_DIR}/2026/book/README.md`. Write nothing else.\n"
    )
}

/// Where the explainer's prompt is mounted, read-only. The container runs
/// detached and takes no stdin, so its shell feeds this file to Claude Code.
pub const PROMPT_PATH: &str = "/prompt.md";

/// The explainer's container, program first: Claude Code on `model`, the explainer role's
/// class's (B-88), in `image`, on the rigs' network, with the explainer's own proxy key and the proxy's address
/// as its only environment, the evidence read-only at [`EVIDENCE_DIR`], the
/// output directory at [`OUT_DIR`] and the `prompt` file read-only at
/// [`PROMPT_PATH`]. It starts detached, with a name and no `--rm`, so the pass
/// goes on and a later pass reads its log and removes it (B-51). The image's
/// shell feeds the prompt to Claude Code on stdin, so the prompt never
/// appears in the argv.
#[allow(clippy::too_many_arguments)]
pub fn container_command(
    model: &str,
    image: &str,
    name: &str,
    network: &str,
    key: &str,
    base_url: &str,
    evidence: &Path,
    out: &Path,
    prompt: &Path,
) -> Vec<String> {
    let mut argv: Vec<String> = [
        "docker", "run", "-d", "--name", name, "--network", network, "--memory", "8g", "--cpus", "6",
        "--cap-drop", "ALL", "--security-opt", "no-new-privileges", "--workdir", OUT_DIR,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    argv.push("--mount".into());
    argv.push(format!("type=bind,src={},dst={EVIDENCE_DIR},readonly", evidence.display()));
    argv.push("--mount".into());
    argv.push(format!("type=bind,src={},dst={OUT_DIR}", out.display()));
    argv.push("--mount".into());
    argv.push(format!("type=bind,src={},dst={PROMPT_PATH},readonly", prompt.display()));
    argv.push("--env".into());
    argv.push(format!("ANTHROPIC_API_KEY={key}"));
    argv.push("--env".into());
    argv.push(format!("ANTHROPIC_BASE_URL={base_url}"));
    argv.push(image.into());
    let claude = [
        "claude", "-p", "--model", model, "--output-format", "stream-json", "--verbose",
        "--dangerously-skip-permissions", "--bare", "--add-dir", EVIDENCE_DIR,
    ]
    .join(" ");
    argv.extend(["sh".into(), "-c".into(), format!("exec {claude} < {PROMPT_PATH}")]);
    argv
}

/// Splits a part's root, `2026` or `dryrun/YYYY`, into the directory above
/// the year and the year, so the checks, which take a year, run on either.
pub fn split_root(root: &str) -> Option<(&str, u16)> {
    let (parent, year) = root.rsplit_once('/').unwrap_or(("", root));
    year.parse().ok().map(|y| (parent, y))
}

/// The chapter's title for the table of contents, from its first `# `
/// heading with any `Day N:` dropped, or `Day N` without one.
pub fn chapter_title(chapter: &str, day: u8) -> String {
    let first = prose_lines(chapter).find_map(|l| l.strip_prefix("# ")).map(str::trim).unwrap_or("");
    let title = match first.split_once(':') {
        Some((head, rest)) if head.trim().strip_prefix("Day ").is_some_and(|n| n.trim().parse::<u8>().is_ok()) => rest.trim(),
        _ => first,
    };
    if title.is_empty() { format!("Day {day}") } else { title.to_string() }
}

/// The categories of the decision records, each once, in order of first use.
pub fn categories(records: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in records {
        let front = split_front_matter(r).0.unwrap_or_default();
        for (k, v) in front {
            if (k == "category" || k == "category_part2") && !v.is_empty() && !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bullet_names_nothing_only_when_its_text_begins_with_none() {
        for b in ["None.", "none", "  NONE found", "Reported: None", "unreported:none."] {
            assert!(names_nothing(b), "{b}");
        }
        for b in ["`none_left`: passed", "Unreported: sorts first", "nothing", "Reported none"] {
            assert!(!names_nothing(b), "{b}");
        }
    }

    #[test]
    fn an_unpriced_row_is_the_roles_rig_with_the_explainers_role_and_no_cost() {
        let rig = factory_core::Rig { name: RIG.into(), harness: HARNESS.into(), model: "m-1".into(), provider: "anthropic".into(), effort: None };
        let ctx = crate::usage::RunContext {
            issue_kind: "puzzle".into(),
            mode: "live".into(),
            started_at: "2026-12-10T05:00:00Z".into(),
            ended_at: "2026-12-10T05:01:00Z".into(),
            ..Default::default()
        };
        let stream = "{\"type\":\"result\",\"subtype\":\"success\",\"usage\":{\"input_tokens\":10,\"output_tokens\":20}}\n";
        let row = unpriced_row(&rig, &ctx, stream).unwrap();
        assert_eq!((row.rig.as_str(), row.harness.as_str(), row.model.as_str(), row.role.as_str()), ("explainer", "claude-code", "m-1", "explainer"));
        assert_eq!((row.tokens_input, row.tokens_output, row.cost_usd), (10, 20, 0.0));
    }

    #[test]
    fn the_explainers_own_key_is_the_one_its_role_has_by_default() {
        assert_eq!(factory_core::rigs::default_key(RIG), KEY_ENV);
    }

    #[test]
    fn a_dry_run_prompt_names_the_dry_run_paths() {
        let p = prompt_in("dryrun/2023", 5, 1, &["rig-a"]);
        assert!(p.contains("`dryrun/2023/rigs/rig-a/day-05/PLAN.md`"), "{p}");
        assert!(p.contains("dryrun/2023/book/day-05.md") && !p.contains("2026/"), "{p}");
        assert_eq!(prompt(5, 1, &["rig-a"]), prompt_in("2026", 5, 1, &["rig-a"]));
    }

    #[test]
    fn the_container_is_detached_with_its_key_its_model_read_only_evidence_and_its_prompt_as_a_file() {
        let argv = container_command("m-1", "img", "n", "net", "k", "http://p", Path::new("/e"), Path::new("/o"), Path::new("/r/prompt.md"));
        let line = argv.join(" ");
        // B-51: detached, named, and kept until a later pass reads its log and removes it.
        assert!(line.starts_with("docker run -d --name n "), "{line}");
        assert!(!argv.iter().any(|a| a == "--rm" || a == "-i"), "{line}");
        assert!(line.contains("type=bind,src=/e,dst=/evidence,readonly"), "{line}");
        assert!(line.contains("type=bind,src=/o,dst=/out ") && !line.contains("dst=/out,readonly"), "{line}");
        assert!(line.contains("type=bind,src=/r/prompt.md,dst=/prompt.md,readonly"), "{line}");
        assert!(line.contains("ANTHROPIC_API_KEY=k") && line.contains("--model m-1"), "{line}");
        // The image's shell feeds the prompt file to Claude Code, so the prompt is never in the argv.
        let n = argv.len();
        assert_eq!(argv[n - 4..n - 1], ["img", "sh", "-c"], "{line}");
        let script = &argv[n - 1];
        assert!(script.starts_with("exec claude -p --model m-1 "), "{script}");
        assert!(script.contains(" --add-dir /evidence ") && script.ends_with(" < /prompt.md"), "{script}");
    }

    #[test]
    fn a_root_splits_into_its_parent_and_year() {
        assert_eq!(split_root("2026"), Some(("", 2026)));
        assert_eq!(split_root("dryrun/2023"), Some(("dryrun", 2023)));
        assert_eq!(split_root("dryrun/x"), None);
    }

    #[test]
    fn a_chapter_title_drops_the_day() {
        assert_eq!(chapter_title("# Day 5: Doubling\n", 5), "Doubling");
        assert_eq!(chapter_title("# Shifts\n", 5), "Shifts");
        assert_eq!(chapter_title("no heading\n", 5), "Day 5");
    }

    #[test]
    fn categories_are_listed_once() {
        let a = "---\ncategory: grid\n---\n";
        let b = "---\ncategory: grid\ncategory_part2: graph search\n---\n";
        assert_eq!(categories(&[a, b, "none"]), ["grid", "graph search"]);
    }

    #[test]
    fn pointers_are_parsed() {
        assert_eq!(parse_pointer("T42"), Some(Pointer::Entry(42)));
        assert_eq!(parse_pointer("D3"), Some(Pointer::Decision(3)));
        assert_eq!(parse_pointer("D"), None);
        assert_eq!(parse_pointer("D3a"), None);
        assert_eq!(parse_pointer("PLAN.md:4"), Some(Pointer::Line("PLAN.md", 4, 4)));
        assert_eq!(parse_pointer("src/main.rs:12"), Some(Pointer::Line("src/main.rs", 12, 12)));
        assert_eq!(parse_pointer("src/main.rs:3-5"), Some(Pointer::Line("src/main.rs", 3, 5)));
        assert_eq!(parse_pointer("PLAN.md"), None);
        assert_eq!(parse_pointer("Tx"), None);
        assert_eq!(parse_pointer("a: b"), None);
        assert_eq!(parse_pointer("std::io"), None);
    }

    #[test]
    fn transcript_entries_are_found_after_markup() {
        let e = transcript_entries("T1 a\n## T2 b\n**T3** c\n[T4] d\nT5x no\nTitle\n  T6\n");
        assert_eq!(e.into_iter().collect::<Vec<_>>(), vec![1, 2, 3, 4, 6]);
    }

    #[test]
    fn links_skip_code_and_external_targets() {
        let text = "[a](x.md#f) `[b](y.md)` [c](https://e.com) [d](#top) [e](<z w.md> \"t\")\n```\n[f](g.md)\n```\n";
        assert_eq!(relative_links(text), vec!["x.md", "z w.md"]);
    }

    #[test]
    fn a_path_cannot_climb_out_of_the_root() {
        let root = Path::new("/r");
        assert_eq!(resolve(root, Path::new("/r/a"), "../../x"), None);
        assert_eq!(resolve(root, Path::new("/r/a"), "/etc/passwd"), None);
        assert_eq!(resolve(root, Path::new("/r/a/b"), "../c.md"), Some(PathBuf::from("/r/a/c.md")));
    }

    #[test]
    fn a_mermaid_block_counts_for_its_own_part_only() {
        let text = "# Part 1\n```mermaid\n# Part 2\n```\n### Part 2: more\n```mermaid\n```\n```rust\n```\n";
        let c = diagrams_by_part(text);
        assert_eq!(c.get(&1), Some(&1));
        assert_eq!(c.get(&2), Some(&1));
    }

    #[test]
    fn a_heading_counts_for_its_own_part_only_and_never_inside_a_fence() {
        let text = "# Day 3\n## Early\n## Part 1\n### The Design Problem\n```text\n## How the rigs differ\n```\n\
                    ## Part 2: more\n#### How the rigs differ ##\n";
        let h = headings_by_part(text);
        assert_eq!(h.get(&1), Some(&vec!["the design problem".to_string()]));
        assert_eq!(h.get(&2), Some(&vec!["how the rigs differ".to_string()]));
        assert_eq!(h.len(), 2, "a heading before any part counts for none: {h:?}");
    }

    #[test]
    fn the_part_two_prompt_asks_for_its_own_design_problem_and_differences() {
        let p = prompt(3, 2, &["alpha"]);
        let part2 = p.split_once("This is Part 2").expect("the Part 2 paragraph").1;
        for h in CHAPTER_SECTIONS {
            assert!(part2.contains(&format!("`{h}`")), "{h} missing from the Part 2 paragraph:\n{part2}");
        }
        assert!(!prompt(3, 1, &["alpha"]).contains("This is Part 2"));
    }

    #[test]
    fn the_plan_check_applies_to_a_plain_plan_and_not_to_a_decision_log() {
        assert!(plan_check_applies("---\nprinciple: x\n---\n\n## Approach\n\nscan\n\n## Self-test\n\nran\n"));
        assert!(!plan_check_applies("# Plan\n\n## Decisions\n\n### D1: chose u64\n\n## Self-test\n"));
    }

    #[test]
    fn the_plan_check_table_lands_at_the_end_of_its_part() {
        let record = "## Plan check\n\n### Sections\n\n- `Approach`: followed\n";
        let chapter = "# Day 3\n\n## Part 1\n\nOne.\n\n## Part 2\n\nTwo.\n";
        let one = with_plan_check_table(chapter, 1, &[("alpha", record)]);
        let (head, tail) = one.split_once("## Part 2").unwrap();
        assert!(head.contains("### Plan check, Part 1") && head.contains("| alpha | 1 | 0 |"), "{one}");
        assert!(tail.contains("Two."));
        assert_eq!(with_plan_check_table(&one, 1, &[("alpha", record)]), one, "added once");
        let two = with_plan_check_table(chapter, 2, &[("alpha", record)]);
        assert!(two.split_once("## Part 2").unwrap().1.contains("### Plan check, Part 2"), "{two}");
        assert_eq!(with_plan_check_table("# Day 3\n", 1, &[]), "# Day 3\n", "no Part 1 section");
    }
}
