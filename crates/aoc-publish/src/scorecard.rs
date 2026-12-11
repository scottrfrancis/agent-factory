//! The running scorecard (B-95, docs/plan.md#publish): two summaries of
//! every day that is over, from day 1 to the day the last unlock ended,
//! written into each day's public PR whichever day it publishes.
//!
//! * `2026/scoreboard.md` holds a table of days by lines, each cell the parts
//!   the line got right of the parts it ran, and a table with a row per line.
//! * The block of the public `README.md` between [`START`] and [`END`] holds
//!   a sentence naming the last day covered and the parts AoC accepted, the
//!   same days-by-lines table, and a link to the scorecard. The rest of the
//!   README is kept byte for byte.
//!
//! Each covered day is a [`DayRuns`], read as the day's own scoreboard reads
//! it, so both count each line's newest run on each part. The summaries print
//! only counts, minutes, millions of tokens and cents, and
//! [`Scorecard::summaries`] checks them against the accepted answers of every
//! day they cover, as the filter checks the day's scoreboard (the data-diode
//! list control pattern): summaries that hold one are left out whole.

use std::collections::BTreeSet;
use std::path::Path;

use crate::day::{DayRuns, cell};
use crate::filter::contains_answer;
use crate::{Error, check_day};

/// Where the scorecard is published.
pub const SCORECARD_PATH: &str = "2026/scoreboard.md";
/// The public repo's front page, whose block the scorecard fills.
pub const README_PATH: &str = "README.md";
/// The line before the README's block.
pub const START: &str = "<!-- scorecard:start -->";
/// The line after the README's block.
pub const END: &str = "<!-- scorecard:end -->";
/// What the PR body and the day's scoreboard say when the summaries are left
/// out.
pub const SCORECARD_WITHHELD: &str =
    "Scorecard withheld: a summary held an accepted answer of a day it covers, so this PR leaves out \
     `2026/scoreboard.md` and the README's block.";

/// Every day that is over, each as its runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Scorecard {
    days: Vec<DayRuns>,
}

impl Scorecard {
    /// The scorecard of `days`, in the order given: day 1 to the last day
    /// over.
    pub fn new(days: Vec<DayRuns>) -> Scorecard {
        Scorecard { days }
    }

    /// Reads days 1 to `last` from the data checkout `data_dir` and the
    /// ledger's text, each with [`DayRuns::read`].
    pub fn read(data_dir: &Path, last: u8, ledger: &str) -> Result<Scorecard, Error> {
        check_day(last)?;
        (1..=last).map(|day| DayRuns::read(data_dir, day, ledger)).collect::<Result<_, _>>().map(Scorecard::new)
    }

    /// The accepted answers of every covered day.
    pub fn accepted_answers(&self) -> Vec<String> {
        self.days.iter().flat_map(DayRuns::accepted_answers).collect()
    }

    /// `2026/scoreboard.md` and `README.md`, the public `readme` with its
    /// block replaced, or `None` when either summary holds an accepted answer
    /// of a covered day. A `readme` without exactly one [`START`] followed by
    /// one [`END`] fails with [`Error::Readme`].
    pub fn summaries(&self, readme: &str) -> Result<Option<[(String, String); 2]>, Error> {
        let block = self.block();
        let readme = replace_block(readme, &block)?;
        let card = self.render();
        let answers = self.accepted_answers();
        if contains_answer(card.as_bytes(), &answers) || contains_answer(block.as_bytes(), &answers) {
            return Ok(None);
        }
        Ok(Some([(SCORECARD_PATH.to_string(), card), (README_PATH.to_string(), readme)]))
    }

    /// The last day covered.
    fn last(&self) -> u8 {
        self.days.last().map_or(0, DayRuns::day)
    }

    /// Every line with a run on a covered day, sorted.
    fn lines(&self) -> Vec<String> {
        let lines: BTreeSet<&str> = self.days.iter().flat_map(|d| d.runs().iter().map(|r| r.name.rig.as_str())).collect();
        lines.into_iter().map(String::from).collect()
    }

    /// `2026/scoreboard.md`: the days-by-lines table, then the per-line one.
    pub fn render(&self) -> String {
        let lines = self.lines();
        let mut out = format!(
            "# Scorecard\n\n\
             Every day that is over, through day {}, counted from each line's newest run on each part, as each \
             day's scoreboard counts them.\n\n\
             ## Days\n\n\
             Each cell holds the parts the line got right of the parts it ran. A dash is a day the line did not \
             run, or a day with no accepted answer. Each day links to its scoreboard.\n\n{}\n\
             ## Lines\n\n\
             For each line: the days it got both parts right, the parts it got right of the parts it ran, its \
             live runs (a backfill of an early day counts as live) and reruns, the median wall time of its runs \
             on each part in minutes, and its tokens in millions and cost, summed. A dash is a number no run \
             recorded.\n\n\
             | Line | Days right | Parts right | Live runs | Reruns | Median minutes, part 1 | Median minutes, part 2 \
             | Tokens in (M) | Tokens out (M) | Cost |\n\
             | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
            self.last(),
            self.days_table(&lines, ""),
        );
        for line in &lines {
            out.push_str(&Tally::of(&self.days, line).row(line));
        }
        out
    }

    /// The README's block: the sentence, the days-by-lines table linked from
    /// the repo's root, and the link to the scorecard.
    pub fn block(&self) -> String {
        let accepted: usize = self.days.iter().map(|d| d.accepted_answers().len()).sum();
        format!(
            "Through day {}, AoC accepted {accepted} of {} parts; each cell holds the parts a line got right of \
             the parts it ran.\n\n{}\n\
             Each line's runs, time, tokens and cost: [`{SCORECARD_PATH}`]({SCORECARD_PATH}).\n",
            self.last(),
            self.days.len() * 2,
            self.days_table(&self.lines(), "2026/"),
        )
    }

    /// The table of days by `lines`, each day linking to
    /// `<prefix>day-DD/scoreboard.md`.
    fn days_table(&self, lines: &[String], prefix: &str) -> String {
        let mut out = String::from("| Day |");
        for line in lines {
            out.push_str(&format!(" {line} |"));
        }
        out.push_str("\n| --- |");
        out.push_str(&" :---: |".repeat(lines.len()));
        out.push('\n');
        for day in &self.days {
            let d = day.day();
            out.push_str(&format!("| [{d}]({prefix}day-{d:02}/scoreboard.md) |"));
            for line in lines {
                out.push_str(&format!(" {} |", cell(parts(day, line), |(right, ran)| format!("{right}/{ran}"))));
            }
            out.push('\n');
        }
        out
    }
}

/// The parts `line` got right of the parts it ran on `day`, or `None` when it
/// has no run that day or the day has no accepted answer.
fn parts(day: &DayRuns, line: &str) -> Option<(usize, usize)> {
    if day.accepted_answers().is_empty() {
        return None;
    }
    let runs: Vec<bool> = day.runs().iter().filter(|r| r.name.rig == line).map(|r| r.right).collect();
    (!runs.is_empty()).then(|| (runs.iter().filter(|&&right| right).count(), runs.len()))
}

/// One line's row of the per-line table, added up over the covered days.
#[derive(Debug, Default)]
struct Tally {
    days_right: usize,
    right: usize,
    ran: usize,
    live: usize,
    reruns: usize,
    walls: [Vec<f64>; 2],
    tokens_input: Option<u64>,
    tokens_output: Option<u64>,
    cost_usd: Option<f64>,
}

impl Tally {
    fn of(days: &[DayRuns], line: &str) -> Tally {
        let mut t = Tally::default();
        for day in days {
            t.days_right += usize::from(day.passing().iter().any(|p| p == line));
            if let Some((right, ran)) = parts(day, line) {
                t.right += right;
                t.ran += ran;
            }
            for run in day.runs().iter().filter(|r| r.name.rig == line) {
                let r = &run.record;
                match r.mode.as_deref() {
                    Some("live" | "backfill") => t.live += 1,
                    Some("rerun") => t.reruns += 1,
                    _ => {}
                }
                t.walls[usize::from(run.name.part) - 1].extend(r.wall_seconds);
                t.tokens_input = sum(t.tokens_input, r.tokens_input);
                t.tokens_output = sum(t.tokens_output, r.tokens_output);
                t.cost_usd = sum(t.cost_usd, r.cost_usd);
            }
        }
        t
    }

    fn row(&self, line: &str) -> String {
        let minutes = |walls: &[f64]| cell(median(walls), |s| format!("{:.1}", s / 60.0));
        let millions = |tokens: Option<u64>| cell(tokens, |t| format!("{:.1}", t as f64 / 1e6));
        format!(
            "| {line} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} |\n",
            self.days_right,
            self.right,
            self.ran,
            self.live,
            self.reruns,
            minutes(&self.walls[0]),
            minutes(&self.walls[1]),
            millions(self.tokens_input),
            millions(self.tokens_output),
            cell(self.cost_usd, |c| format!("${c:.2}")),
        )
    }
}

/// `total` with `value` added, or whichever of them there is.
fn sum<T: std::ops::Add<Output = T>>(total: Option<T>, value: Option<T>) -> Option<T> {
    match (total, value) {
        (Some(t), Some(v)) => Some(t + v),
        (t, v) => t.or(v),
    }
}

/// The middle value, or the mean of the middle two; `None` for no values.
fn median(values: &[f64]) -> Option<f64> {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(v[n / 2]),
        _ => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// `readme` with the text between [`START`] and [`END`] replaced by a line
/// break and `block`. Fails unless `readme` holds exactly one of each, the
/// start first.
pub fn replace_block(readme: &str, block: &str) -> Result<String, Error> {
    let one = |marker: &str| readme.matches(marker).count() == 1;
    match (readme.find(START), readme.find(END)) {
        (Some(start), Some(end)) if one(START) && one(END) && start < end => {
            Ok(format!("{}{START}\n{block}{}", &readme[..start], &readme[end..]))
        }
        _ => Err(Error::Readme(format!("README.md must hold one {START} line followed by one {END} line"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::day::{RecordName, Row};

    #[test]
    fn the_block_between_the_markers_is_replaced_and_the_rest_kept() {
        let readme = format!("a\r\n{START}\nold\n{END}\nb");
        assert_eq!(replace_block(&readme, "new\n").unwrap(), format!("a\r\n{START}\nnew\n{END}\nb"));
        assert_eq!(replace_block(&format!("{START}{END}"), "x\n").unwrap(), format!("{START}\nx\n{END}"));
    }

    #[test]
    fn a_readme_without_one_start_marker_before_one_end_marker_fails() {
        for bad in [
            String::from("no markers\n"),
            format!("{START}\n"),
            format!("{END}\n"),
            format!("{END}\n{START}\n"),
            format!("{START}\n{START}\n{END}\n"),
            format!("{START}\n{END}\n{END}\n"),
        ] {
            assert!(matches!(replace_block(&bad, "x\n"), Err(Error::Readme(_))), "{bad:?}");
        }
    }

    #[test]
    fn the_median_is_the_middle_value_or_the_mean_of_the_middle_two() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0]), Some(3.0));
        assert_eq!(median(&[9.0, 1.0, 4.0]), Some(4.0));
        assert_eq!(median(&[9.0, 1.0, 4.0, 2.0]), Some(3.0));
    }

    #[test]
    fn a_sum_adds_the_values_there_are() {
        assert_eq!(sum(None::<u64>, None), None);
        assert_eq!(sum(Some(2u64), None), Some(2));
        assert_eq!(sum(None, Some(3u64)), Some(3));
        assert_eq!(sum(Some(2u64), Some(3)), Some(5));
    }

    fn run(rig: &str, part: u8, mode: &str, answer: &str) -> (RecordName, Row) {
        let name = RecordName { day: 1, part, issue: 1, run: 1, rig: rig.into() };
        (name, Row { mode: Some(mode.into()), answer: Some(answer.into()), ..Row::default() })
    }

    #[test]
    fn a_backfill_counts_as_live_and_a_summary_holding_an_accepted_answer_is_left_out() {
        let runs = vec![run("rig-a", 1, "backfill", "111"), run("rig-a", 2, "rerun", "222"), run("rig-b", 1, "dry-run", "0")];
        let card = Scorecard::new(vec![DayRuns::new(1, runs.clone(), [Some("111".into()), Some("222".into())])]);
        assert!(card.render().contains("| rig-a | 1 | 2/2 | 1 | 1 | - | - | - | - | - |\n"), "{}", card.render());
        assert!(card.render().contains("| rig-b | 0 | 0/1 | 0 | 0 |"), "{}", card.render());
        let readme = format!("{START}\n{END}\n");
        assert!(card.summaries(&readme).unwrap().is_some());
        // An answer the summaries print by chance: the day's number in its link.
        let leaky = Scorecard::new(vec![DayRuns::new(1, runs, [Some("day-01".into()), None])]);
        assert_eq!(leaky.summaries(&readme).unwrap(), None);
        assert!(leaky.summaries("no markers").is_err());
    }
}
