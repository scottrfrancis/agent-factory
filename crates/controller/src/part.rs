//! One part's issue thread, read and planned: which of hasami's rejections
//! become bounds, and which runs a pass starts. Pure logic, so the controller
//! program only wires `gh`, git and Docker around it.

use std::collections::{BTreeMap, BTreeSet};

use acceptance::Bounds;
use factory_core::{AgreedResult, Feedback, ResultComment, SCOTT_ACCOUNT, Verdict};

use crate::puzzle::apply_verdict;

/// The most runs the controller starts for one rig, or for the validator, on
/// one part: the first and two reruns.
pub const MAX_RUNS: u32 = 3;

/// Verdicts that narrow the bounds.
pub const BOUND_VERDICTS: &[&str] = &["too-high", "too-low", "wrong"];

/// Verdicts that send a rig back to work: the bounds verdicts, and hasami's
/// rebuild disagreeing with dev's result.
pub const RERUN_VERDICTS: &[&str] = &["too-high", "too-low", "wrong", "mismatch", "build-failed", "tests-failed"];

/// One part's issue thread as the controller reads it: Scott's puzzle results
/// for this part and hasami's verdicts, each with its comment id. Every other
/// comment is ignored, so a forged verdict moves nothing.
#[derive(Debug, Clone, Default)]
pub struct PartThread {
    pub results: Vec<(u64, ResultComment)>,
    pub verdicts: Vec<(u64, Verdict)>,
    /// The lines each result names, by its comment id: its `rigs:`, or its `rig:` (B-66).
    pub named: Vec<(u64, Vec<String>)>,
    /// Scott's `factory-feedback v1` comments, oldest first (B-66).
    pub feedbacks: Vec<(u64, Feedback)>,
}

impl PartThread {
    pub fn read(part: u8, comments: &[poller::Comment]) -> Self {
        let mut t = PartThread::default();
        for c in comments {
            if let Ok(r) = AgreedResult::parse(&c.author, &c.body) {
                if r.result.kind == "puzzle" && r.result.part == Some(part) {
                    t.named.push((c.id, r.lines()));
                    t.results.push((c.id, r.result));
                }
            } else if let Ok(v) = Verdict::parse(&c.author, &c.body) {
                t.verdicts.push((c.id, v));
            } else if let Ok(f) = Feedback::parse(&c.author, &c.body) {
                if c.author == SCOTT_ACCOUNT {
                    t.feedbacks.push((c.id, f));
                }
            }
        }
        t
    }

    /// The lines the result with comment id `id` names, or none for no such result.
    pub fn lines_of(&self, id: u64) -> Vec<String> {
        self.named.iter().find(|(i, _)| *i == id).map(|(_, l)| l.clone()).unwrap_or_default()
    }

    /// The bounds from every rejection hasami has written on the part.
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::default();
        for (_, v) in &self.verdicts {
            apply_verdict(&mut b, v);
        }
        b
    }

    /// The last verdict other than `wait` that answers `r`, with its id.
    pub(crate) fn final_verdict(&self, r: &ResultComment) -> Option<(u64, &Verdict)> {
        self.verdicts
            .iter()
            .filter(|(_, v)| v.commit == r.commit && v.result != "wait")
            .filter(|(_, v)| v.answer.is_none() || v.answer == r.answer)
            .map(|(id, v)| (*id, v))
            .next_back()
    }

    /// True when a result on the part awaits its verdict or was accepted:
    /// an answer has reached the gate, so the failing-suite path waits.
    pub fn at_the_gate(&self) -> bool {
        self.results
            .iter()
            .map(|(_, r)| self.final_verdict(r))
            .any(|v| v.is_none_or(|(_, v)| v.result == "accepted"))
    }

    /// True when hasami's `accepted` verdict names a result on the part: the
    /// gate has accepted the part, so every rig's crate may go to `main`.
    pub fn accepted(&self) -> bool {
        self.results.iter().any(|(_, r)| {
            self.verdicts
                .iter()
                .any(|(_, v)| v.result == "accepted" && v.commit == r.commit && (v.answer.is_none() || v.answer == r.answer))
        })
    }

    /// The ids of the verdicts that narrow the bounds, oldest first.
    pub fn bound_verdict_ids(&self) -> Vec<u64> {
        self.verdicts.iter().filter(|(_, v)| BOUND_VERDICTS.contains(&v.result.as_str())).map(|(id, _)| *id).collect()
    }

    /// The rerun verdicts on `rig`'s results, as (verdict id, answer, word).
    fn rejections(&self, rig: &str) -> Vec<(u64, String, String)> {
        self.results
            .iter()
            .filter(|(_, r)| r.rig == rig)
            .filter_map(|(_, r)| self.final_verdict(r).map(|(id, v)| (id, r, v)))
            .filter(|(_, _, v)| RERUN_VERDICTS.contains(&v.result.as_str()))
            .map(|(id, r, v)| (id, r.answer.clone().unwrap_or_default(), v.result.clone()))
            .collect()
    }
}

/// One suite case a rig's binary failed: the case's name and input, what the
/// suite expected, and what the binary printed (or how it ended, when it
/// printed nothing usable).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FailedCase {
    pub case: String,
    pub input: String,
    pub expected: String,
    pub printed: String,
}

/// How often the controller has started a seat on a part, which verdict
/// comments it has already acted on, and, for a solver, its binary's last
/// answer on the real input and the suite cases that binary failed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunState {
    pub runs: u32,
    pub handled: Vec<u64>,
    pub answer: Option<String>,
    pub failed: Vec<FailedCase>,
    /// The seat's proxy key was spent (docs/plan.md#controller, B-41): it was
    /// skipped before it started, or the proxy refused its run for the
    /// budget. A `budget-out` seat is never rerun on the part, and never
    /// holds the part back from stuck while another seat can still answer.
    pub budget_out: bool,
    /// The seat of line G dropped out (docs/plan.md#line-g-on-bladerunner14): the laptop did not
    /// answer, the session dropped, or the run or its collect failed there. Like a `budget-out`
    /// seat it is never rerun on the part and never holds the part back from stuck, so the other
    /// lines go on as if it had not run.
    pub dropout: bool,
    /// The feedback round the seat's last run started in, 0 before any rejection (B-66).
    pub round: u32,
    /// The seat's place in the order the lines printed their answers, 0 before any answer: the
    /// lines an agreed answer names are listed in this order (B-66).
    pub printed: u64,
}

/// What the controller remembers of one part between passes. The issue
/// thread stays the record of what was posted; this only stops a pass from
/// starting the same run again. `stuck` is set once the stuck comment is
/// written, so it is written once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartState {
    pub validator: RunState,
    pub rigs: BTreeMap<String, RunState>,
    pub stuck: bool,
    /// The validator finished and the suite holds no example: the part's
    /// examples state no answer to its question, or use a different
    /// parameter from the real puzzle.
    pub empty_suite: bool,
    /// Each rig's last branch on the part, as `branch@tip`, once it is on
    /// `main`, so a later pass need not clone the data repo to know it.
    pub merged: Vec<String>,
    /// A closed issue whose part the gate never accepted: nothing of it goes
    /// to `main`, and later passes skip it.
    pub closed_idle: bool,
    /// The recipe hashes the solver seats on the part ran with, each once
    /// (docs/plan.md#prompt-layers).
    pub recipes: Vec<String>,
    /// The solver seats on the part ran with different recipes.
    pub recipe_mismatch: bool,
    /// The last place given in the order the lines printed their answers.
    pub printed_seq: u64,
}

/// One solver run to start, with the rejections of the rig's earlier answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolverPlan {
    pub rig: String,
    /// (answer, verdict word), oldest first.
    pub feedback: Vec<(String, String)>,
    verdicts: Vec<u64>,
}

impl SolverPlan {
    /// A run of `rig` with no feedback of its own: a held part's rework, whose prompt carries the
    /// newest feedback comment's words instead (B-66).
    pub fn held(rig: &str) -> Self {
        SolverPlan { rig: rig.to_string(), feedback: Vec::new(), verdicts: Vec::new() }
    }
}

/// The runs one pass starts on one part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartPlan {
    pub validator: bool,
    pub solvers: Vec<SolverPlan>,
}

impl PartPlan {
    pub fn is_empty(&self) -> bool {
        !self.validator && self.solvers.is_empty()
    }
}

/// Decides which runs to start on a part. Every rig runs once; a rig whose
/// result awaits its verdict, or was accepted, is left alone; a rejected rig
/// reruns once per new rejection with the feedback in its prompt; and no seat
/// runs more than [`MAX_RUNS`] times. The validator writes the suite once and
/// revises it after each new rejection, or when its suite is missing.
pub fn plan_part(thread: &PartThread, rigs: &[String], state: &PartState, suite_exists: bool) -> PartPlan {
    let v = &state.validator;
    let new_bounds = thread.bound_verdict_ids().iter().any(|id| !v.handled.contains(id));
    let validator = !v.budget_out && v.runs < MAX_RUNS && (v.runs == 0 || !suite_exists || new_bounds);

    let mut solvers = Vec::new();
    for rig in rigs {
        let finals: Vec<Option<&Verdict>> = thread
            .results
            .iter()
            .filter(|(_, r)| &r.rig == rig)
            .map(|(_, r)| thread.final_verdict(r).map(|(_, v)| v))
            .collect();
        if finals.iter().any(Option::is_none) || finals.iter().flatten().any(|v| v.result == "accepted") {
            continue;
        }
        let seen = state.rigs.get(rig).cloned().unwrap_or_default();
        if seen.runs >= MAX_RUNS || seen.budget_out || seen.dropout {
            continue;
        }
        let rejections = thread.rejections(rig);
        let fresh = rejections.iter().any(|(id, _, _)| !seen.handled.contains(id));
        if seen.runs == 0 || fresh {
            solvers.push(SolverPlan {
                rig: rig.clone(),
                feedback: rejections.iter().map(|(_, a, w)| (a.clone(), w.clone())).collect(),
                verdicts: rejections.iter().map(|(id, _, _)| *id).collect(),
            });
        }
    }
    PartPlan { validator, solvers }
}

impl PartState {
    /// Every seat run once, with nothing handled: the state after a first
    /// pass on a quiet thread.
    pub fn after_first_pass(rigs: &[String]) -> Self {
        let one = RunState { runs: 1, ..RunState::default() };
        PartState {
            validator: one.clone(),
            rigs: rigs.iter().map(|r| (r.clone(), one.clone())).collect(),
            stuck: false,
            empty_suite: false,
            merged: Vec::new(),
            closed_idle: false,
            recipes: Vec::new(),
            recipe_mismatch: false,
            printed_seq: 0,
        }
    }

    /// Records a run of the validator (`None`) or of a line started in feedback `round`, with
    /// the rejections it has seen as handled. Called before the run starts, as
    /// [`PartState::started`] is, so a crash never repeats it.
    pub fn start_in_round(&mut self, rig: Option<&str>, round: u32, rejections: &[u64]) {
        let seat = match rig {
            None => &mut self.validator,
            Some(rig) => self.rigs.entry(rig.to_string()).or_default(),
        };
        seat.runs += 1;
        seat.round = round;
        merge(&mut seat.handled, rejections);
    }

    /// Records that the runs of `plan`, already counted by [`PartState::started`], start in
    /// feedback `round` and have seen the rejections `rejections`.
    pub fn in_round(&mut self, plan: &PartPlan, round: u32, rejections: &[u64]) {
        if plan.validator {
            self.validator.round = round;
            merge(&mut self.validator.handled, rejections);
        }
        for s in &plan.solvers {
            let seat = self.rigs.entry(s.rig.clone()).or_default();
            seat.round = round;
            merge(&mut seat.handled, rejections);
        }
    }

    /// Gives `rig` the next place in the order the lines printed their answers, when it printed
    /// one.
    pub fn printed(&mut self, rig: &str, answer: Option<&str>) {
        if answer.is_none() {
            return;
        }
        self.printed_seq += 1;
        self.rigs.entry(rig.to_string()).or_default().printed = self.printed_seq;
    }

    /// Records the runs of `plan` as started, and the verdicts they answer as
    /// handled. Called before the runs start, so a crash never repeats them.
    pub fn started(&mut self, plan: &PartPlan, thread: &PartThread) {
        if plan.validator {
            self.validator.runs += 1;
            merge(&mut self.validator.handled, &thread.bound_verdict_ids());
        }
        for s in &plan.solvers {
            let st = self.rigs.entry(s.rig.clone()).or_default();
            st.runs += 1;
            merge(&mut st.handled, &s.verdicts);
        }
    }

    /// Records the recipe hash a solver seat on the part runs with, and
    /// whether the part's solvers now hold more than one recipe. Says
    /// whether this recipe made the mismatch.
    pub fn ran_recipe(&mut self, hash: &str) -> bool {
        if hash.is_empty() || self.recipes.iter().any(|h| h == hash) {
            return false;
        }
        self.recipes.push(hash.to_string());
        let all: Vec<&str> = self.recipes.iter().map(String::as_str).collect();
        let was = self.recipe_mismatch;
        self.recipe_mismatch = crate::prompts::recipe_mismatch(&all);
        self.recipe_mismatch && !was
    }

    pub fn to_json(&self) -> String {
        let seat = |s: &RunState| {
            let failed: Vec<serde_json::Value> = s
                .failed
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "case": f.case, "input": f.input, "expected": f.expected, "printed": f.printed,
                    })
                })
                .collect();
            let budget = s.budget_out.then_some(crate::budget::BUDGET_OUT);
            let mut seat =
                serde_json::json!({ "runs": s.runs, "handled": s.handled, "answer": s.answer, "failed": failed, "budget": budget });
            if s.dropout {
                seat["dropout"] = serde_json::json!(true);
            }
            seat["round"] = serde_json::json!(s.round);
            seat["printed"] = serde_json::json!(s.printed);
            seat
        };
        let rigs: serde_json::Map<String, serde_json::Value> =
            self.rigs.iter().map(|(k, v)| (k.clone(), seat(v))).collect();
        serde_json::json!({ "validator": seat(&self.validator), "rigs": rigs, "stuck": self.stuck, "empty_suite": self.empty_suite,
            "merged": self.merged, "closed_idle": self.closed_idle,
            "recipes": self.recipes, "recipe_mismatch": self.recipe_mismatch, "printed_seq": self.printed_seq }).to_string()
    }

    /// Reads [`PartState::to_json`]; anything unreadable is a fresh state,
    /// and a field an older state file lacks takes its default.
    pub fn from_json(text: &str) -> Self {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Self::default() };
        let text = |x: &serde_json::Value| x.as_str().unwrap_or_default().to_string();
        let seat = |s: &serde_json::Value| RunState {
            runs: s["runs"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
            handled: s["handled"].as_array().into_iter().flatten().filter_map(|n| n.as_u64()).collect(),
            answer: s["answer"].as_str().map(str::to_string),
            failed: s["failed"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| FailedCase {
                    case: text(&f["case"]),
                    input: text(&f["input"]),
                    expected: text(&f["expected"]),
                    printed: text(&f["printed"]),
                })
                .collect(),
            budget_out: s["budget"].as_str() == Some(crate::budget::BUDGET_OUT),
            dropout: s["dropout"].as_bool().unwrap_or(false),
            round: s["round"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
            printed: s["printed"].as_u64().unwrap_or(0),
        };
        PartState {
            validator: seat(&v["validator"]),
            rigs: v["rigs"].as_object().into_iter().flatten().map(|(k, s)| (k.clone(), seat(s))).collect(),
            stuck: v["stuck"].as_bool().unwrap_or(false),
            empty_suite: v["empty_suite"].as_bool().unwrap_or(false),
            merged: v["merged"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect(),
            closed_idle: v["closed_idle"].as_bool().unwrap_or(false),
            recipes: v["recipes"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect(),
            recipe_mismatch: v["recipe_mismatch"].as_bool().unwrap_or(false),
            printed_seq: v["printed_seq"].as_u64().unwrap_or(0),
        }
    }
}

fn merge(into: &mut Vec<u64>, ids: &[u64]) {
    for id in ids {
        if !into.contains(id) {
            into.push(*id);
        }
    }
}

/// One solver rerun, with the rig's own failing cases for its prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RigRerun {
    pub rig: String,
    pub cases: Vec<FailedCase>,
}

/// What the controller does on a part where every seat has finished and no
/// answer went to the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureStep {
    /// Rerun these rigs, each with its own failing cases.
    Rerun(Vec<RigRerun>),
    /// Comment once that the part is stuck, with this body.
    Stuck(String),
    /// Start nothing.
    Idle,
}

/// The longest expected or printed text the stuck comment quotes per case.
const STUCK_QUOTE_CAP: usize = 200;

/// The name of the failed case that stands for the real input: the binary
/// printed no answer there, or one the bounds rule out.
pub const REAL_CASE: &str = "real";

/// The first line of the stuck comment, by which a restart finds it.
pub const STUCK_HEADLINE: &str = "This part is stuck:";

/// The answers that go to the gate by consensus: each answer on the real
/// input that two or more rigs print and the bounds allow, with those rigs
/// in name order (N-version programming: independent versions that agree
/// outrank a failed example). A rig whose failed cases include
/// [`REAL_CASE`] printed no answer the bounds allow, so it never agrees.
pub fn consensus(state: &PartState) -> Vec<(String, Vec<String>)> {
    let mut by_answer: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (rig, s) in &state.rigs {
        if s.failed.iter().any(|f| f.case == REAL_CASE) {
            continue;
        }
        if let Some(a) = s.answer.as_deref() {
            by_answer.entry(a).or_default().push(rig.clone());
        }
    }
    by_answer.into_iter().filter(|(_, rigs)| rigs.len() >= 2).map(|(a, rigs)| (a.to_string(), rigs)).collect()
}

/// The lines to comment by consensus as a seat ends (B-59), as (answer, line) in answer and then
/// line order: every line whose last answer another line also printed inside `bounds`
/// ([`consensus`]), from this round or an earlier one. A line whose seat is still `running` is
/// left to be commented for its own answer when its seat ends, though the answer it printed
/// before counts toward agreement; and a line the thread already holds a result of that answer
/// from is not commented again. Any two lines count here; [`to_comment_under`] takes the part's
/// [`Quorum`].
pub fn to_comment(state: &PartState, bounds: &Bounds, thread: &PartThread, running: &[String]) -> Vec<(String, String)> {
    to_comment_under(state, bounds, thread, running, &Quorum::AnyTwo)
}

/// Which lines must agree before their answer goes to the gate, picked for each part: a Strategy,
/// and the rung of the escalation ladder (dot-patterns `escalation-ladder`) a claim climbs to when
/// the suite cannot check it. With a case in the suite, or on a rerun, any two lines count (B-59).
/// On a live, backfill or dry-run part whose suite is empty, no example checked the answer, so the
/// lines that print it must name at least two different models (B-70): lines on one model share
/// that model's mistakes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quorum {
    /// Any two lines.
    AnyTwo,
    /// Lines on at least two different models, compared by the `model` field: each line's model by
    /// its name, from `config/rigs.toml`. A line the map does not hold names no model.
    TwoModels(BTreeMap<String, String>),
}

impl Quorum {
    /// Whether `rigs`, two or more lines that print one answer ([`consensus`]), meet the quorum.
    pub fn met(&self, rigs: &[String]) -> bool {
        match self {
            Quorum::AnyTwo => true,
            Quorum::TwoModels(models) => named_models(models, rigs).len() >= 2,
        }
    }
}

/// The different models `rigs` name in `models`, in order.
fn named_models<'m>(models: &'m BTreeMap<String, String>, rigs: &[String]) -> BTreeSet<&'m str> {
    rigs.iter().filter_map(|r| models.get(r).map(String::as_str)).collect()
}

/// [`to_comment`] under `quorum`: an answer whose lines fall short of it is left, its lines
/// commented on nothing, until a line that brings the quorum prints it too, in this round or a
/// later one (B-70).
pub fn to_comment_under(
    state: &PartState,
    bounds: &Bounds,
    thread: &PartThread,
    running: &[String],
    quorum: &Quorum,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (answer, rigs) in consensus(state) {
        if bounds.check(&answer).is_err() || !quorum.met(&rigs) {
            continue;
        }
        for rig in rigs {
            let commented = thread.results.iter().any(|(_, r)| r.rig == rig && r.answer.as_deref() == Some(answer.as_str()));
            if !commented && !running.contains(&rig) {
                out.push((answer.clone(), rig));
            }
        }
    }
    out
}

/// [`plan_failure_with`] on a part where a single line's answer that passed
/// the suite went to the gate on its own, as on a rerun; `revised` is kept
/// for callers and changes nothing.
pub fn plan_failure(state: &mut PartState, revised: bool) -> FailureStep {
    let _ = revised;
    plan_failure_with(state, true)
}

/// Decides the next step on a part where no answer went to the gate, from
/// each rig's last answer and failing cases in `state`, and records the
/// runs it starts there (before they start, as [`PartState::started`] does).
/// The suite holds only the puzzle's examples, so the validator never reruns
/// here. `alone` says whether a single line's answer that passed the suite
/// went to the gate on its own: true on a rerun, false on a live, backfill or
/// dry-run part, where that answer waits for a second line to print it (B-59).
///
/// - A part already commented stuck, or one no rig has run on, starts
///   nothing.
/// - With an empty suite, a part where no two rigs agree is stuck at once:
///   nothing can tell their answers apart. Where two agree, consensus has
///   already sent the answer to the gate, so nothing starts. Any two lines
///   count here; [`plan_failure_under`] takes the part's [`Quorum`].
/// - With `alone`, a part where a rig's answer passed a non-empty suite
///   starts nothing.
/// - Otherwise each rig with failing cases and a run left reruns with its
///   own failing cases.
/// - When nothing can start and no rig has a run left, the part is stuck:
///   the body of the one stuck comment lists each rig's last answer and
///   failing cases. Without `alone`, a line whose answer passed the suite
///   alone counts as out of runs. A part with nothing to start where a rig
///   still has a run left (its crate never built, say) waits.
pub fn plan_failure_with(state: &mut PartState, alone: bool) -> FailureStep {
    plan_failure_under(state, alone, &Quorum::AnyTwo)
}

/// [`plan_failure_with`] under the part's `quorum` (B-70). With an empty
/// suite, an agreement counts only when its lines meet the quorum: lines on
/// one model that agree have sent nothing to the gate, so with no other
/// agreement the part is stuck, and the stuck comment names the lines that
/// agreed and the model they share.
pub fn plan_failure_under(state: &mut PartState, alone: bool, quorum: &Quorum) -> FailureStep {
    if state.stuck || state.rigs.values().all(|s| s.runs == 0) {
        return FailureStep::Idle;
    }
    if state.empty_suite {
        if consensus(state).iter().any(|(_, rigs)| quorum.met(rigs)) {
            return FailureStep::Idle;
        }
        state.stuck = true;
        return FailureStep::Stuck(stuck_body(state, quorum));
    }
    if alone && state.rigs.values().any(|s| s.answer.is_some() && s.failed.is_empty()) {
        return FailureStep::Idle;
    }
    let reruns: Vec<RigRerun> = state
        .rigs
        .iter()
        .filter(|(_, s)| !s.failed.is_empty() && s.runs < MAX_RUNS && !s.budget_out && !s.dropout)
        .map(|(rig, s)| RigRerun { rig: rig.clone(), cases: s.failed.clone() })
        .collect();
    if !reruns.is_empty() {
        for r in &reruns {
            if let Some(s) = state.rigs.get_mut(&r.rig) {
                s.runs += 1;
            }
        }
        return FailureStep::Rerun(reruns);
    }

    if state.rigs.values().any(|s| s.runs < MAX_RUNS && !s.budget_out && !s.dropout && !waits_alone(s, alone)) {
        // A rig with a run left but no failing case (its crate never
        // built, say) is not out of runs, so the part is not yet stuck. A
        // `budget-out` seat can answer nothing more, so the part waits for
        // no such seat, nor for a line whose answer passed the suite alone
        // where one line is not a vote.
        return FailureStep::Idle;
    }
    state.stuck = true;
    FailureStep::Stuck(stuck_body(state, quorum))
}

/// Decides the next step on a part held in feedback `round` (B-66) where no answer went to the
/// gate, as [`plan_failure_with`] does on a part with no rejection, under the rule that a line
/// runs at most once in a round, its own failing cases included. So nothing reruns here: a line
/// that has run in the round waits for the next one. A part where two lines agree inside
/// `bounds`, or where a line can still run in the round, waits. Once every line has run in the
/// round, or can run no more, with no two agreeing inside the bounds, the part is commented
/// stuck once. Any two lines count here; [`plan_failure_held_under`] takes the part's [`Quorum`].
pub fn plan_failure_held(state: &mut PartState, bounds: &Bounds, round: u32) -> FailureStep {
    plan_failure_held_under(state, bounds, round, &Quorum::AnyTwo)
}

/// [`plan_failure_held`] under the part's `quorum` (B-70): with an empty suite an agreement keeps
/// the part waiting only when its lines meet the quorum, so lines on one model that agree, with
/// every line run in the round, leave the part stuck, and the stuck comment names them and the
/// model they share.
pub fn plan_failure_held_under(state: &mut PartState, bounds: &Bounds, round: u32, quorum: &Quorum) -> FailureStep {
    if state.stuck || state.rigs.values().all(|s| s.runs == 0) {
        return FailureStep::Idle;
    }
    if consensus(state).iter().any(|(answer, rigs)| bounds.check(answer).is_ok() && quorum.met(rigs)) {
        return FailureStep::Idle;
    }
    let can_run = |s: &RunState| s.runs < MAX_RUNS && !s.budget_out && !s.dropout && !crate::hold::ran_in_round(s, round);
    if state.rigs.values().any(can_run) {
        return FailureStep::Idle;
    }
    state.stuck = true;
    let who = match quorum {
        Quorum::AnyTwo => "no two",
        Quorum::TwoModels(_) => "no two lines on different models",
    };
    let why = format!("every line has run in feedback round {round} and {who} agree on an answer inside the bounds");
    FailureStep::Stuck(stuck_body_because(state, &why, quorum))
}

/// Whether a line's answer passed the suite alone on a part where it does not
/// go to the gate on its own (B-59): a live, backfill or dry-run part. The
/// line has nothing to fix, so it never reruns, and it counts as out of runs.
fn waits_alone(s: &RunState, alone: bool) -> bool {
    !alone && s.answer.is_some() && s.failed.is_empty()
}

/// The longest case input a prompt quotes inline; a longer one is only named
/// by its file in the workspace.
pub const PROMPT_INPUT_CAP: usize = 1000;

fn case_lines(name: &str, input: &str, file: &str) -> String {
    if name == REAL_CASE {
        "  input: your real input, /puzzle/input.txt\n".to_string()
    } else if input.len() <= PROMPT_INPUT_CAP {
        format!("  input (also in {file}):\n{}\n", indent(input))
    } else {
        format!("  input: {} bytes, in {file}\n", input.len())
    }
}

fn indent(text: &str) -> String {
    text.trim_end_matches('\n').lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
}

/// The part of a solver's rerun prompt that gives it its own failing cases:
/// each case's input (inline when short, and always in
/// `feedback/<case>.input` in its workspace), the expected output and what
/// its binary printed.
pub fn rerun_feedback(cases: &[FailedCase]) -> String {
    let mut text = String::from(
        "\n\nYour binary from your last run failed these cases of the validator's acceptance suite. Fix your solution so it prints the expected output on each.\n",
    );
    for f in cases {
        if f.case == REAL_CASE {
            text.push_str(&format!("\n- the real input: {}\n", f.expected));
        } else {
            text.push_str(&format!("\n- case {}\n", f.case));
        }
        text.push_str(&case_lines(&f.case, &f.input, &format!("feedback/{}.input", f.case)));
        if f.case != REAL_CASE {
            text.push_str(&format!("  expected:\n{}\n", indent(&f.expected)));
        }
        text.push_str(&format!("  your binary printed:\n{}\n", indent(&f.printed)));
    }
    text
}

/// A short, one-line quote of `text` for a comment.
fn quote(text: &str) -> String {
    let one_line = text.trim().replace('\n', "\\n").replace('`', "'");
    if one_line.chars().count() > STUCK_QUOTE_CAP {
        let cut: String = one_line.chars().take(STUCK_QUOTE_CAP).collect();
        format!("`{cut}`...")
    } else {
        format!("`{one_line}`")
    }
}

/// The stuck comment: every rig's last answer and failing cases, and under
/// [`Quorum::TwoModels`] each set of lines that agreed on one model, with
/// that model (B-70).
fn stuck_body(state: &PartState, quorum: &Quorum) -> String {
    let why = match (state.empty_suite, quorum) {
        (false, _) => "no answer went to the gate, and no rig has a run left",
        (true, Quorum::AnyTwo) => "the suite holds none of the puzzle's examples and no two rigs agree on an answer",
        (true, Quorum::TwoModels(_)) => {
            "the suite holds none of the puzzle's examples and no two lines on different models agree on an answer"
        }
    };
    stuck_body_because(state, why, quorum)
}

/// The stuck comment saying `why`, with every rig's last answer and failing cases, and under
/// [`Quorum::TwoModels`] each set of lines that agreed on one model, with that model (B-70).
fn stuck_body_because(state: &PartState, why: &str, quorum: &Quorum) -> String {
    let mut body = format!("{STUCK_HEADLINE} {why}, so the controller starts nothing more on it.\n");
    if let Quorum::TwoModels(models) = quorum {
        for (answer, rigs) in consensus(state).iter().filter(|(_, rigs)| !quorum.met(rigs)) {
            let on = named_models(models, rigs).into_iter().next().map_or("on no model config/rigs.toml names".into(), |m| format!("all on {m}"));
            body.push_str(&format!(
                "\n{} agree on {}, {on}: with no example in the suite, an answer needs lines on two different models.\n",
                rigs.join(", "),
                quote(answer)
            ));
        }
    }
    for (rig, s) in &state.rigs {
        let answer = s.answer.as_deref().map_or_else(|| "none".to_string(), quote);
        body.push_str(&format!("\n- {rig}: last answer {answer}"));
        if s.budget_out {
            body.push_str(&format!(", {}", crate::budget::BUDGET_OUT));
        }
        if s.failed.is_empty() {
            body.push_str(", no failing case recorded");
        }
        for f in &s.failed {
            body.push_str(&format!("\n  - case {}: expected {}, printed {}", f.case, quote(&f.expected), quote(&f.printed)));
        }
    }
    body.push('\n');
    body
}

/// The branch a rig's crate is pushed to: unique per issue and run.
pub fn solve_branch(day: u8, part: u8, rig: &str, issue: u64, run: u32) -> String {
    format!("solve/day-{day:02}-part-{part}-{rig}-i{issue}-r{run}")
}

/// The issue and run of `branch` when it is one of [`solve_branch`]'s names
/// for `rig` on the day's part, else `None`.
pub fn solve_branch_run(branch: &str, day: u8, part: u8, rig: &str) -> Option<(u64, u32)> {
    let rest = branch.strip_prefix(&format!("solve/day-{day:02}-part-{part}-{rig}-i"))?;
    let (issue, run) = rest.split_once("-r")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(issue) || !digits(run) {
        return None;
    }
    Some((issue.parse().ok()?, run.parse().ok()?))
}

/// A rig's last branch for the day's part among `branches`: the one with the
/// highest run on `issue`, or, with no issue given, on the highest issue.
pub fn last_branch(branches: &[&str], day: u8, part: u8, rig: &str, issue: Option<u64>) -> Option<String> {
    branches
        .iter()
        .filter_map(|b| solve_branch_run(b, day, part, rig).map(|key| (key, *b)))
        .filter(|((i, _), _)| issue.is_none_or(|want| *i == want))
        .max_by_key(|(key, _)| *key)
        .map(|(_, b)| b.to_string())
}

/// Where the data repo keeps each run's record, one file per run.
pub const RECORDS_DIR: &str = "2026/records";

/// The issue and run of a run record's path on the data repo,
/// `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl`, when it is `rig`'s on the
/// day's part, else `None`.
pub fn record_run(path: &str, day: u8, part: u8, rig: &str) -> Option<(u64, u32)> {
    let rest = path.strip_prefix(&format!("{RECORDS_DIR}/day-{day:02}-part-{part}-i"))?.strip_suffix(".jsonl")?;
    let (issue, rest) = rest.split_once('-')?;
    let run = rest.strip_prefix(rig)?.strip_prefix("-r")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(issue) || !digits(run) {
        return None;
    }
    Some((issue.parse().ok()?, run.parse().ok()?))
}

/// A rig's last run record for the day's part among `paths`, as its issue
/// and run: the highest run on `issue`, or, with no issue given, on the
/// highest issue.
pub fn last_record(paths: &[&str], day: u8, part: u8, rig: &str, issue: Option<u64>) -> Option<(u64, u32)> {
    paths
        .iter()
        .filter_map(|p| record_run(p, day, part, rig))
        .filter(|(i, _)| issue.is_none_or(|want| *i == want))
        .max()
}

/// The part 1 branch a rig's part 2 seat starts from: the rig's last branch
/// on the day's newest part 1 issue, the highest issue among every rig's part
/// 1 `branches` and run `records`. `None` when the rig has no branch on that
/// issue, as when the gate merged it into `main` and deleted it: the seat
/// then starts from `main`, never from an older issue's branch. `branches`
/// holds only those with a crate at their rig's crate path.
pub fn part1_base(branches: &[&str], records: &[&str], day: u8, rigs: &[&str], rig: &str) -> Option<String> {
    let newest = rigs
        .iter()
        .flat_map(|r| {
            let on_branches = branches.iter().filter_map(move |b| solve_branch_run(b, day, 1, r));
            on_branches.chain(records.iter().filter_map(move |p| record_run(p, day, 1, r)))
        })
        .map(|(issue, _)| issue)
        .max()?;
    last_branch(branches, day, 1, rig, Some(newest))
}

/// The hold file under `$AF_HOME` (`~/af/HOLD` on dev): the lines to keep out of the run (B-65).
pub const HOLD_FILE: &str = "HOLD";

/// What a hold file's text names among `rigs`: the lines held, in the file's order and each
/// once, and the names `rigs` does not hold. One rig name per line, trimmed; a blank line and a
/// line starting with `#` name nothing.
pub fn held_lines(text: &str, rigs: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut held, mut unknown) = (Vec::new(), Vec::new());
    for name in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let list = if rigs.iter().any(|r| r == name) { &mut held } else { &mut unknown };
        if !list.iter().any(|n: &String| n == name) {
            list.push(name.to_string());
        }
    }
    (held, unknown)
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use factory_core::SCOTT_ACCOUNT;

    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";
    const HASAMI: &str = factory_core::HASAMI_ACCOUNT;

    fn result(rig: &str, commit: &str, answer: &str) -> String {
        ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: format!("solve/day-05-{rig}"),
            base: H1.into(),
            commit: commit.into(),
            answer: Some(answer.into()),
            tests: None,
        }
        .render()
    }

    fn verdict(commit: &str, answer: &str, word: &str) -> String {
        Verdict { commit: commit.into(), answer: Some(answer.into()), result: word.into(), wait_seconds: None }.render()
    }

    fn c(id: u64, author: &str, body: String) -> poller::Comment {
        poller::Comment { id, author: author.into(), body }
    }

    fn rigs() -> Vec<String> {
        vec!["rig-a".into(), "rig-b".into()]
    }

    #[test]
    fn a_part_is_accepted_only_by_hasamis_accepted_verdict_on_one_of_its_results() {
        let none = PartThread::read(1, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))]);
        assert!(!none.accepted());
        let rejected = PartThread::read(
            1,
            &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "too-high"))],
        );
        assert!(!rejected.accepted());
        let stray = PartThread::read(1, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H1, "42", "accepted"))]);
        assert!(!stray.accepted(), "a verdict on no result of the part accepts nothing");
        let accepted = PartThread::read(
            1,
            &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "accepted"))],
        );
        assert!(accepted.accepted());
    }

    #[test]
    fn a_rigs_last_branch_is_its_highest_run_on_the_part() {
        let names: Vec<String> = [
            solve_branch(5, 1, "rig-a", 12, 1),
            solve_branch(5, 1, "rig-a", 12, 2),
            solve_branch(5, 1, "rig-a", 12, 10),
            solve_branch(5, 1, "rig-a-x", 12, 11),
            solve_branch(5, 2, "rig-a", 12, 12),
            solve_branch(4, 1, "rig-a", 12, 13),
            solve_branch(5, 1, "rig-b", 12, 14),
            solve_branch(5, 1, "rig-a", 9, 15),
            "solve/day-05-part-1-rig-a-i12-rX".into(),
            "main".into(),
        ]
        .into();
        assert_eq!(solve_branch_run(&solve_branch(5, 1, "rig-a", 12, 3), 5, 1, "rig-a"), Some((12, 3)));
        assert_eq!(solve_branch_run(&solve_branch(5, 1, "rig-a-x", 12, 3), 5, 1, "rig-a"), None);
        let cands: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(last_branch(&cands, 5, 1, "rig-a", Some(12)), Some(solve_branch(5, 1, "rig-a", 12, 10)));
        // Any issue: the highest issue, then the highest run.
        assert_eq!(last_branch(&cands, 5, 1, "rig-a", None), Some(solve_branch(5, 1, "rig-a", 12, 10)));
        assert_eq!(last_branch(&cands, 5, 1, "rig-c", None), None);
        assert_eq!(last_branch(&cands, 5, 1, "rig-a", Some(9)), Some(solve_branch(5, 1, "rig-a", 9, 15)));
    }

    #[test]
    fn a_record_path_names_its_rigs_issue_and_run_on_the_part() {
        assert_eq!(record_run("2026/records/day-05-part-1-i12-rig-a-r3.jsonl", 5, 1, "rig-a"), Some((12, 3)));
        assert_eq!(record_run("2026/records/day-05-part-2-i21-rig-a-r10.jsonl", 5, 2, "rig-a"), Some((21, 10)));
        for (path, day, part, rig) in [
            ("2026/records/day-05-part-1-i12-rig-a-x-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-b-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r3.jsonl", 5, 2, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r3.jsonl", 4, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r3.json", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r3.jsonl.gz", 5, 1, "rig-a"),
            ("2026/runs/day-05-part-1-i12-rig-a-r3.jsonl", 5, 1, "rig-a"),
            ("dryrun/2026/records/day-05-part-1-i12-rig-a-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-iX-rig-a-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i-rig-a-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-rX.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r.jsonl", 5, 1, "rig-a"),
            // A sign is no digit, though `parse` takes it.
            ("2026/records/day-05-part-1-i+12-rig-a-r3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-r+3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12-rig-a-3.jsonl", 5, 1, "rig-a"),
            ("2026/records/day-05-part-1-i12rig-a-r3.jsonl", 5, 1, "rig-a"),
        ] {
            assert_eq!(record_run(path, day, part, rig), None, "{path} as {rig}'s day {day} part {part}");
        }
    }

    #[test]
    fn a_rigs_last_record_is_its_highest_run_on_the_issue_or_on_the_highest_issue() {
        let paths = [
            "2026/records/day-05-part-1-i12-rig-a-r1.jsonl",
            "2026/records/day-05-part-1-i12-rig-a-r2.jsonl",
            "2026/records/day-05-part-1-i12-rig-a-r10.jsonl",
            "2026/records/day-05-part-1-i9-rig-a-r15.jsonl",
            "2026/records/day-05-part-1-i12-rig-a-x-r11.jsonl",
            "2026/records/day-05-part-2-i30-rig-a-r12.jsonl",
            "2026/records/day-04-part-1-i31-rig-a-r13.jsonl",
            "2026/records/day-05-part-1-i32-rig-b-r14.jsonl",
        ];
        assert_eq!(last_record(&paths, 5, 1, "rig-a", Some(12)), Some((12, 10)));
        assert_eq!(last_record(&paths, 5, 1, "rig-a", Some(9)), Some((9, 15)));
        assert_eq!(last_record(&paths, 5, 1, "rig-a", Some(13)), None);
        assert_eq!(last_record(&paths, 5, 1, "rig-a", None), Some((12, 10)));
        assert_eq!(last_record(&paths, 5, 1, "rig-c", None), None);
    }

    #[test]
    fn a_part_2_seat_starts_from_its_branch_on_the_days_newest_part_1_issue_or_from_main() {
        let rigs = ["rig-a", "rig-b", "rig-c"];
        let (a6, a12, a12r2, b6, c6) = (
            solve_branch(5, 1, "rig-a", 6, 1),
            solve_branch(5, 1, "rig-a", 12, 1),
            solve_branch(5, 1, "rig-a", 12, 2),
            solve_branch(5, 1, "rig-b", 6, 1),
            solve_branch(5, 1, "rig-c", 6, 4),
        );
        // No record on main: the rig's last branch on the highest issue.
        let branches = [a6.as_str(), a12.as_str(), a12r2.as_str(), b6.as_str(), c6.as_str()];
        assert_eq!(part1_base(&branches, &[], 5, &rigs, "rig-a"), Some(a12r2.clone()));
        // Another rig ran on issue 12 and rig-b did not: an older issue's branch is never taken.
        assert_eq!(part1_base(&branches, &[], 5, &rigs, "rig-b"), None);
        assert_eq!(part1_base(&[c6.as_str()], &[], 5, &rigs, "rig-c"), Some(c6.clone()));
        // The gate merged rig-b's issue 12 branch and deleted it: its record on main names the issue.
        let records = ["2026/records/day-05-part-1-i12-rig-b-r1.jsonl"];
        assert_eq!(part1_base(&[b6.as_str(), c6.as_str()], &records, 5, &rigs, "rig-b"), None);
        assert_eq!(part1_base(&[b6.as_str(), c6.as_str()], &records, 5, &rigs, "rig-c"), None);
        assert_eq!(part1_base(&branches, &records, 5, &rigs, "rig-a"), Some(a12r2.clone()));
        // Records and branches of another day, of part 2, or of a rig outside the list count for nothing.
        let others = [
            "2026/records/day-04-part-1-i40-rig-b-r1.jsonl",
            "2026/records/day-05-part-2-i41-rig-b-r1.jsonl",
            "2026/records/day-05-part-1-i42-rig-z-r1.jsonl",
        ];
        let (d4, p2, z) =
            (solve_branch(4, 1, "rig-a", 43, 1), solve_branch(5, 2, "rig-a", 44, 1), solve_branch(5, 1, "rig-z", 45, 1));
        let with_others = [b6.as_str(), d4.as_str(), p2.as_str(), z.as_str()];
        assert_eq!(part1_base(&with_others, &others, 5, &rigs, "rig-b"), Some(b6.clone()));
        assert_eq!(part1_base(&[], &[], 5, &rigs, "rig-a"), None);
    }

    #[test]
    fn a_new_part_starts_the_validator_and_every_rig() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::default(), false);
        assert!(p.validator);
        assert_eq!(p.solvers.iter().map(|s| s.rig.as_str()).collect::<Vec<_>>(), ["rig-a", "rig-b"]);
        assert!(p.solvers.iter().all(|s| s.feedback.is_empty()));
    }

    #[test]
    fn only_hasamis_verdicts_and_scotts_results_count() {
        let t = PartThread::read(
            1,
            &[
                c(1, "mallory", result("rig-a", H2, "42")),
                c(2, "mallory", verdict(H2, "42", "too-high")),
                c(3, HASAMI, result("rig-a", H2, "42")),
            ],
        );
        assert!(t.results.is_empty() && t.verdicts.is_empty());
        assert_eq!(t.bounds().check("42").ok(), Some(()));
    }

    #[test]
    fn results_for_the_other_part_are_ignored() {
        let t = PartThread::read(2, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))]);
        assert!(t.results.is_empty());
    }

    #[test]
    fn rejections_become_bounds() {
        let t = PartThread::read(
            1,
            &[
                c(1, HASAMI, verdict(H2, "50", "too-high")),
                c(2, HASAMI, verdict(H2, "10", "too-low")),
                c(3, HASAMI, verdict(H2, "30", "wrong")),
                c(4, HASAMI, verdict(H2, "20", "mismatch")),
            ],
        );
        let b = t.bounds();
        assert!(b.check("50").is_err() && b.check("10").is_err() && b.check("30").is_err());
        assert!(b.check("20").is_ok() && b.check("42").is_ok());
    }

    #[test]
    fn a_result_awaiting_its_verdict_is_not_rerun() {
        let t = PartThread::read(1, &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))]);
        let state = PartState::after_first_pass(&rigs());
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(!p.validator);
        assert!(p.solvers.is_empty(), "{p:?}");
    }

    #[test]
    fn a_wait_verdict_still_awaits_the_real_one() {
        let t = PartThread::read(
            1,
            &[c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, Verdict {
                commit: H2.into(),
                answer: Some("42".into()),
                result: "wait".into(),
                wait_seconds: Some(60),
            }
            .render())],
        );
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn a_rig_that_ran_and_failed_is_not_rerun_without_new_feedback() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn a_rejection_reruns_its_rig_and_the_validator_with_the_feedback_once() {
        let comments =
            [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "too-high"))];
        let t = PartThread::read(1, &comments);
        let mut state = PartState::after_first_pass(&rigs());
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(p.validator, "the validator revises its tests after a rejection");
        assert_eq!(p.solvers.len(), 1);
        assert_eq!(p.solvers[0].rig, "rig-a");
        assert_eq!(p.solvers[0].feedback, vec![("42".to_string(), "too-high".to_string())]);

        state.started(&p, &t);
        let again = plan_part(&t, &rigs(), &state, true);
        assert!(again.solvers.is_empty() && !again.validator, "handled once: {again:?}");
    }

    #[test]
    fn an_accepted_rig_is_never_rerun() {
        let comments = [
            c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")),
            c(2, HASAMI, verdict(H2, "42", "accepted")),
            c(3, HASAMI, verdict(H1, "41", "too-low")),
        ];
        let t = PartThread::read(1, &comments);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), true);
        assert!(p.solvers.iter().all(|s| s.rig != "rig-a"), "{p:?}");
    }

    #[test]
    fn retries_are_capped() {
        let comments =
            [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "wrong"))];
        let t = PartThread::read(1, &comments);
        let mut state = PartState::after_first_pass(&rigs());
        state.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        state.validator.runs = MAX_RUNS;
        let p = plan_part(&t, &rigs(), &state, true);
        assert!(p.solvers.is_empty() && !p.validator, "{p:?}");
    }

    #[test]
    fn the_validator_reruns_when_its_suite_is_missing() {
        let t = PartThread::read(1, &[]);
        let p = plan_part(&t, &rigs(), &PartState::after_first_pass(&rigs()), false);
        assert!(p.validator);
    }

    #[test]
    fn state_round_trips_through_json() {
        let mut s = PartState::after_first_pass(&rigs());
        s.rigs.get_mut("rig-b").unwrap().handled.push(7);
        s.validator.handled.push(9);
        assert_eq!(PartState::from_json(&s.to_json()), s);
        assert_eq!(PartState::from_json("not json"), PartState::default());
    }

    fn failed(case: &str) -> FailedCase {
        FailedCase { case: case.into(), input: "in\n".into(), expected: "5".into(), printed: "6".into() }
    }

    fn failing(seats: &[(&str, Option<&str>, Vec<FailedCase>)]) -> PartState {
        let mut s = PartState::after_first_pass(&rigs());
        for (rig, answer, f) in seats {
            let seat = s.rigs.get_mut(*rig).unwrap();
            seat.answer = answer.map(str::to_string);
            seat.failed = f.clone();
        }
        s
    }

    #[test]
    fn a_result_awaiting_its_verdict_or_accepted_is_at_the_gate() {
        assert!(!PartThread::read(1, &[]).at_the_gate());
        let pending = [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42"))];
        assert!(PartThread::read(1, &pending).at_the_gate());
        let rejected = [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "wrong"))];
        assert!(!PartThread::read(1, &rejected).at_the_gate());
        let accepted = [c(1, SCOTT_ACCOUNT, result("rig-a", H2, "42")), c(2, HASAMI, verdict(H2, "42", "accepted"))];
        assert!(PartThread::read(1, &accepted).at_the_gate());
    }

    #[test]
    fn a_part_where_an_answer_passed_reruns_nothing() {
        let mut s = failing(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("41"), vec![failed("01")])]);
        let before = s.clone();
        assert_eq!(plan_failure(&mut s, false), FailureStep::Idle);
        assert_eq!(s, before);
    }

    #[test]
    fn a_rig_with_a_run_left_but_nothing_to_fix_keeps_the_part_from_stuck() {
        let mut s = failing(&[("rig-a", Some("1"), vec![failed("01")])]);
        s.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        s.validator.runs = MAX_RUNS;
        // rig-b never built: no answer, no failing case, one run used.
        assert_eq!(plan_failure(&mut s, false), FailureStep::Idle);
        assert!(!s.stuck);
    }

    #[test]
    fn a_part_no_rig_has_run_on_starts_nothing() {
        let mut s = PartState::default();
        assert_eq!(plan_failure(&mut s, false), FailureStep::Idle);
        assert!(!s.stuck);
    }

    #[test]
    fn an_answer_the_bounds_rule_out_is_not_sent_to_the_validator() {
        let real = FailedCase { case: REAL_CASE.into(), input: String::new(), expected: "x".into(), printed: "9".into() };
        let mut s = failing(&[("rig-a", Some("9"), vec![real.clone()]), ("rig-b", Some("9"), vec![real.clone()])]);
        let FailureStep::Rerun(r) = plan_failure(&mut s, false) else { panic!("expected Rerun") };
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].cases, vec![real]);
        assert_eq!(s.validator.runs, 1);
    }

    #[test]
    fn the_rerun_feedback_gives_the_input_the_expected_and_the_printed_output() {
        let long = FailedCase { case: "02".into(), input: "x".repeat(PROMPT_INPUT_CAP + 1), expected: "E2".into(), printed: "P2".into() };
        let text = rerun_feedback(&[FailedCase { input: "IN-ONE\n".into(), ..failed("01") }, long]);
        for needle in ["case 01", "IN-ONE", "feedback/01.input", "5", "6", "case 02", "E2", "P2", "feedback/02.input"] {
            assert!(text.contains(needle), "{needle} missing from {text}");
        }
        assert!(!text.contains(&"x".repeat(PROMPT_INPUT_CAP + 1)), "a long input is only named");
    }

    fn three(seats: &[(&str, Option<&str>, Vec<FailedCase>)]) -> PartState {
        let names = ["rig-a".to_string(), "rig-b".to_string(), "rig-c".to_string()];
        let mut s = PartState::after_first_pass(&names);
        for (rig, answer, f) in seats {
            let seat = s.rigs.get_mut(*rig).unwrap();
            seat.answer = answer.map(str::to_string);
            seat.failed = f.clone();
        }
        s
    }

    #[test]
    fn rigs_that_agree_on_a_failing_answer_rerun_and_the_validator_does_not() {
        let mut s = failing(&[("rig-a", Some("9"), vec![failed("01")]), ("rig-b", Some("9"), vec![failed("01")])]);
        let FailureStep::Rerun(r) = plan_failure(&mut s, false) else { panic!("expected Rerun") };
        assert_eq!(r.len(), 2);
        assert_eq!(s.validator.runs, 1, "the suite holds the puzzle's examples; the validator never reruns on a failure");
    }

    #[test]
    fn an_empty_suite_with_differing_answers_is_stuck_at_once() {
        let mut s = three(&[("rig-a", Some("41"), vec![]), ("rig-b", Some("43"), vec![]), ("rig-c", Some("44"), vec![])]);
        s.empty_suite = true;
        let FailureStep::Stuck(body) = plan_failure(&mut s, false) else { panic!("expected Stuck") };
        assert!(body.starts_with(STUCK_HEADLINE), "{body}");
        assert!(body.contains("41") && body.contains("43") && body.contains("44"), "{body}");
        assert!(s.stuck);
        assert_eq!(plan_failure(&mut s, false), FailureStep::Idle, "said once");
    }

    #[test]
    fn an_empty_suite_where_two_rigs_agree_is_not_stuck() {
        let mut s = three(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("42"), vec![]), ("rig-c", Some("44"), vec![])]);
        s.empty_suite = true;
        assert_eq!(plan_failure(&mut s, false), FailureStep::Idle);
        assert!(!s.stuck);
    }

    #[test]
    fn consensus_groups_two_or_more_rigs_with_the_same_answer_inside_the_bounds() {
        let real = FailedCase { case: REAL_CASE.into(), ..failed("x") };
        let s = three(&[("rig-a", Some("42"), vec![failed("01")]), ("rig-b", Some("42"), vec![]), ("rig-c", Some("9"), vec![])]);
        assert_eq!(consensus(&s), vec![("42".to_string(), vec!["rig-a".to_string(), "rig-b".to_string()])]);
        let s = three(&[("rig-a", Some("42"), vec![real.clone()]), ("rig-b", Some("42"), vec![real]), ("rig-c", None, vec![])]);
        assert!(consensus(&s).is_empty(), "an answer the bounds rule out never goes by consensus");
        let s = three(&[("rig-a", Some("1"), vec![]), ("rig-b", Some("2"), vec![]), ("rig-c", None, vec![])]);
        assert!(consensus(&s).is_empty());
    }

    #[test]
    fn the_empty_suite_flag_round_trips() {
        let mut s = PartState::after_first_pass(&rigs());
        s.empty_suite = true;
        assert_eq!(PartState::from_json(&s.to_json()), s);
    }

    #[test]
    fn the_branches_put_on_main_and_a_closed_idle_part_round_trip() {
        let mut s = PartState::after_first_pass(&rigs());
        s.merged = vec![format!("{}@{H1}", solve_branch(5, 1, "rig-a", 12, 1))];
        s.closed_idle = true;
        assert_eq!(PartState::from_json(&s.to_json()), s);
        let old = PartState::from_json(r#"{"validator":{"runs":1},"rigs":{}}"#);
        assert!(old.merged.is_empty() && !old.closed_idle, "an older state file merged nothing");
    }

    #[test]
    fn a_budget_out_seat_is_never_planned() {
        let t = PartThread::read(1, &[]);
        let mut s = PartState::default();
        s.validator.budget_out = true;
        s.rigs.insert("rig-b".into(), RunState { budget_out: true, ..RunState::default() });
        let p = plan_part(&t, &rigs(), &s, false);
        assert!(!p.validator, "{p:?}");
        assert_eq!(p.solvers.iter().map(|s| s.rig.as_str()).collect::<Vec<_>>(), ["rig-a"]);
    }

    #[test]
    fn a_budget_out_seat_neither_reruns_nor_holds_the_part_from_stuck() {
        let mut s = failing(&[("rig-a", Some("7"), vec![failed("01")])]);
        s.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        let b = s.rigs.get_mut("rig-b").unwrap();
        b.runs = 1;
        b.failed = vec![failed("01")];
        b.budget_out = true;
        let FailureStep::Stuck(body) = plan_failure(&mut s, false) else { panic!("expected Stuck") };
        assert!(body.contains("rig-b: last answer none, budget-out"), "{body}");
    }

    #[test]
    fn budget_out_round_trips_and_says_budget_out() {
        let mut s = PartState::after_first_pass(&rigs());
        s.rigs.get_mut("rig-b").unwrap().budget_out = true;
        s.validator.budget_out = true;
        let text = s.to_json();
        assert!(text.contains("budget-out"), "{text}");
        assert_eq!(PartState::from_json(&text), s);
    }

    #[test]
    fn a_dropout_seat_is_not_planned_again_rerun_or_waited_for() {
        let t = PartThread::read(1, &[]);
        let mut s = PartState::default();
        s.rigs.insert("rig-b".into(), RunState { runs: 1, dropout: true, ..RunState::default() });
        let p = plan_part(&t, &rigs(), &s, false);
        assert_eq!(p.solvers.iter().map(|s| s.rig.as_str()).collect::<Vec<_>>(), ["rig-a"]);

        let mut s = failing(&[("rig-a", Some("7"), vec![failed("01")])]);
        s.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        let b = s.rigs.get_mut("rig-b").unwrap();
        b.runs = 1;
        b.dropout = true;
        assert!(matches!(plan_failure(&mut s.clone(), false), FailureStep::Stuck(_)), "the part does not wait for the dropout");
        s.rigs.get_mut("rig-b").unwrap().failed = vec![failed("01")];
        assert!(matches!(plan_failure(&mut s, false), FailureStep::Stuck(_)), "nor reruns it");
    }

    #[test]
    fn a_dropout_round_trips_and_is_written_only_when_set() {
        let mut s = PartState::after_first_pass(&rigs());
        assert!(!s.to_json().contains("dropout"));
        s.rigs.get_mut("rig-b").unwrap().dropout = true;
        let text = s.to_json();
        assert!(text.contains("\"dropout\":true"), "{text}");
        assert_eq!(PartState::from_json(&text), s);
    }

    #[test]
    fn the_stuck_comment_starts_with_its_headline() {
        let mut s = failing(&[("rig-a", Some("1"), vec![failed("01")]), ("rig-b", None, vec![])]);
        for seat in s.rigs.values_mut() {
            seat.runs = MAX_RUNS;
        }
        s.validator.runs = MAX_RUNS;
        let FailureStep::Stuck(body) = plan_failure(&mut s, false) else { panic!("expected Stuck") };
        assert!(body.starts_with(STUCK_HEADLINE), "{body}");
        assert!(body.contains("rig-b: last answer none"), "{body}");
    }

    #[test]
    fn branch_names_fit_the_pattern() {
        let b = solve_branch(5, 1, "rig-a", 12, 2);
        assert!(factory_core::thread::is_branch(&b), "{b}");
        assert_eq!(b, "solve/day-05-part-1-rig-a-i12-r2");
    }

    #[test]
    fn the_thread_reads_each_results_lines_and_scotts_feedback_comments() {
        let named = factory_core::AgreedResult {
            result: ResultComment::parse(SCOTT_ACCOUNT, &result("rig-a", H2, "42")).unwrap(),
            rigs: Some(vec!["rig-a".into(), "rig-b".into()]),
        };
        let f = factory_core::Feedback {
            round: 1,
            rejected: "42".into(),
            result: "too-high".into(),
            low: None,
            high: Some("42".into()),
            wrong: vec![],
            lines: vec!["rig-a".into(), "rig-b".into()],
            time: "2026-12-07T05:00:00Z".into(),
        };
        let t = PartThread::read(
            1,
            &[
                c(1, SCOTT_ACCOUNT, named.render()),
                c(2, SCOTT_ACCOUNT, result("rig-c", H1, "9")),
                c(3, SCOTT_ACCOUNT, f.render()),
                c(4, "mallory", f.render()),
            ],
        );
        assert_eq!(t.results.len(), 2);
        assert_eq!(t.lines_of(1), ["rig-a", "rig-b"]);
        assert_eq!(t.lines_of(2), ["rig-c"]);
        assert!(t.lines_of(5).is_empty());
        assert_eq!(t.feedbacks, vec![(3, f)]);
    }
}

#[cfg(test)]
mod vote_tests {
    use super::*;
    use factory_core::SCOTT_ACCOUNT;

    /// Each line's last answer and failed cases, after one run each.
    fn answered(seats: &[(&str, Option<&str>, Vec<FailedCase>)]) -> PartState {
        let names: Vec<String> = seats.iter().map(|(rig, _, _)| rig.to_string()).collect();
        let mut s = PartState::after_first_pass(&names);
        for (rig, answer, failed) in seats {
            let seat = s.rigs.get_mut(*rig).unwrap();
            seat.answer = answer.map(str::to_string);
            seat.failed = failed.clone();
        }
        s
    }

    fn example(case: &str) -> FailedCase {
        FailedCase { case: case.into(), input: "in\n".into(), expected: "5".into(), printed: "6".into() }
    }

    /// A result comment of `rig` with `answer`, as the thread holds it.
    fn commented(id: u64, rig: &str, answer: &str) -> poller::Comment {
        let body = ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: solve_branch(5, 1, rig, 12, 1),
            base: "1".repeat(40),
            commit: "2".repeat(40),
            answer: Some(answer.into()),
            tests: None,
        }
        .render();
        poller::Comment { id, author: SCOTT_ACCOUNT.into(), body }
    }

    fn picks(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, r)| (a.to_string(), r.to_string())).collect()
    }

    #[test]
    fn two_lines_that_agree_are_each_commented_though_one_failed_an_example_and_a_lone_line_is_not() {
        let quiet = PartThread::default();
        let s = answered(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("42"), vec![example("01")]), ("rig-c", Some("9"), vec![])]);
        assert_eq!(to_comment(&s, &Bounds::default(), &quiet, &[]), picks(&[("42", "rig-a"), ("42", "rig-b")]));
        let lone = answered(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("7"), vec![example("01")]), ("rig-c", None, vec![])]);
        assert!(to_comment(&lone, &Bounds::default(), &quiet, &[]).is_empty(), "one line is not a vote");
    }

    #[test]
    fn an_agreed_answer_the_bounds_rule_out_is_not_commented() {
        let s = answered(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("42"), vec![]), ("rig-c", Some("30"), vec![])]);
        let bounds = Bounds::parse("too_high = [\"42\"]\n").unwrap();
        assert!(to_comment(&s, &bounds, &PartThread::default(), &[]).is_empty());
    }

    #[test]
    fn a_running_lines_earlier_answer_counts_toward_agreement_but_it_waits_for_its_seat_to_end() {
        let s = answered(&[("rig-a", Some("42"), vec![example("01")]), ("rig-b", Some("42"), vec![example("01")])]);
        let running = vec!["rig-a".to_string()];
        assert_eq!(to_comment(&s, &Bounds::default(), &PartThread::default(), &running), picks(&[("42", "rig-b")]));
    }

    #[test]
    fn a_line_the_thread_holds_with_that_answer_is_not_commented_twice() {
        let s = answered(&[("rig-a", Some("42"), vec![]), ("rig-b", Some("42"), vec![]), ("rig-c", Some("42"), vec![])]);
        // rig-b's earlier result was another answer, so it is commented for this one.
        let thread = PartThread::read(1, &[commented(1, "rig-a", "42"), commented(2, "rig-b", "41")]);
        assert_eq!(to_comment(&s, &Bounds::default(), &thread, &[]), picks(&[("42", "rig-b"), ("42", "rig-c")]));
    }

    #[test]
    fn on_a_live_part_a_lone_suite_passer_waits_and_the_lines_with_failing_cases_rerun() {
        let seats = [("rig-a", Some("42"), vec![]), ("rig-b", Some("41"), vec![example("01")])];
        let mut live = answered(&seats);
        let FailureStep::Rerun(r) = plan_failure_with(&mut live, false) else { panic!("expected Rerun") };
        assert_eq!(r.iter().map(|x| x.rig.as_str()).collect::<Vec<_>>(), ["rig-b"]);
        let mut rerun = answered(&seats);
        assert_eq!(plan_failure_with(&mut rerun, true), FailureStep::Idle, "on a rerun the passing answer went alone");
    }

    #[test]
    fn on_a_live_part_a_lone_suite_passer_counts_as_out_of_runs_so_the_part_is_stuck_once() {
        let seats = [("rig-a", Some("42"), vec![]), ("rig-b", Some("41"), vec![example("01")])];
        // rig-a passed alone in its first run; rig-b has used every run.
        let spent_b = |mut s: PartState| {
            s.rigs.get_mut("rig-b").unwrap().runs = MAX_RUNS;
            s
        };
        let mut live = spent_b(answered(&seats));
        let FailureStep::Stuck(body) = plan_failure_with(&mut live, false) else { panic!("expected Stuck") };
        assert!(body.contains("rig-a: last answer `42`"), "{body}");
        assert!(live.stuck);
        assert_eq!(plan_failure_with(&mut live, false), FailureStep::Idle, "said once");
        let mut rerun = spent_b(answered(&seats));
        assert_eq!(plan_failure_with(&mut rerun, true), FailureStep::Idle, "on a rerun its answer went alone");
    }

    #[test]
    fn on_a_live_part_a_line_with_a_run_left_and_no_answer_still_keeps_the_part_from_stuck() {
        // rig-b never built: no answer and no failing case, with a run left.
        let mut live = answered(&[("rig-a", Some("1"), vec![example("01")]), ("rig-b", None, vec![])]);
        live.rigs.get_mut("rig-a").unwrap().runs = MAX_RUNS;
        assert_eq!(plan_failure_with(&mut live, false), FailureStep::Idle);
        assert!(!live.stuck);
    }

    #[test]
    fn on_a_live_part_a_lone_suite_passer_with_no_run_left_leaves_the_part_stuck() {
        let seats = [("rig-a", Some("42"), vec![]), ("rig-b", Some("41"), vec![example("01")])];
        let spent = |mut s: PartState| {
            for seat in s.rigs.values_mut() {
                seat.runs = MAX_RUNS;
            }
            s
        };
        let mut live = spent(answered(&seats));
        assert!(matches!(plan_failure_with(&mut live, false), FailureStep::Stuck(_)));
        assert!(live.stuck);
        let mut rerun = spent(answered(&seats));
        assert_eq!(plan_failure_with(&mut rerun, true), FailureStep::Idle);
    }
    #[test]
    fn a_seat_started_in_a_round_keeps_the_round_its_run_count_and_every_rejection_it_has_seen() {
        let mut s = PartState::default();
        s.start_in_round(None, 1, &[7]);
        s.start_in_round(Some("rig-a"), 2, &[7, 9]);
        s.start_in_round(Some("rig-a"), 2, &[9]);
        assert_eq!((s.validator.runs, s.validator.round, s.validator.handled.clone()), (1, 1, vec![7]));
        let a = &s.rigs["rig-a"];
        assert_eq!((a.runs, a.round, a.handled.clone()), (2, 2, vec![7, 9]));
        assert_eq!(PartState::from_json(&s.to_json()), s, "the rounds survive the state file");
    }

    #[test]
    fn the_runs_of_a_plan_take_the_round_they_start_in() {
        let mut s = PartState::default();
        let plan = PartPlan { validator: true, solvers: vec![SolverPlan::held("rig-a")] };
        s.started(&plan, &PartThread::default());
        s.in_round(&plan, 2, &[4, 6]);
        assert_eq!((s.validator.runs, s.validator.round, s.validator.handled.clone()), (1, 2, vec![4, 6]));
        assert_eq!((s.rigs["rig-a"].runs, s.rigs["rig-a"].round, s.rigs["rig-a"].handled.clone()), (1, 2, vec![4, 6]));
        assert!(s.rigs.get("rig-b").is_none());
    }

    #[test]
    fn each_answer_a_line_prints_takes_the_next_place_in_the_order() {
        let mut s = PartState::default();
        s.printed("rig-b", Some("42"));
        s.printed("rig-a", Some("42"));
        s.printed("rig-c", None);
        let (a, b) = (&s.rigs["rig-a"], &s.rigs["rig-b"]);
        assert!(b.printed < a.printed, "{s:?}");
        assert_eq!(s.rigs.get("rig-c").map_or(0, |r| r.printed), 0, "no answer, no place");
        assert_eq!(PartState::from_json(&s.to_json()), s);
    }

    /// Lines that each ran in feedback round `round`, with their answers and failed cases.
    fn held(seats: &[(&str, Option<&str>, Vec<FailedCase>)], round: u32) -> PartState {
        let mut s = answered(seats);
        for seat in s.rigs.values_mut() {
            seat.round = round;
        }
        s
    }

    #[test]
    fn on_a_held_part_a_line_that_ran_in_the_round_never_reruns_on_its_failing_cases() {
        let seats = [("rig-a", Some("30"), vec![example("01")]), ("rig-b", Some("31"), vec![example("01")])];
        let mut s = held(&seats, 1);
        let FailureStep::Stuck(body) = plan_failure_held(&mut s, &Bounds::default(), 1) else { panic!("expected Stuck") };
        assert!(body.starts_with(STUCK_HEADLINE) && body.contains("feedback round 1"), "{body}");
        assert!(body.contains("rig-a: last answer `30`"), "{body}");
        assert!(s.stuck);
        assert_eq!(s.rigs["rig-a"].runs, 1, "no rerun was counted");
        assert_eq!(plan_failure_held(&mut s, &Bounds::default(), 1), FailureStep::Idle, "said once");
    }

    #[test]
    fn on_a_held_part_a_line_still_to_run_in_the_round_keeps_the_part_from_stuck() {
        let seats = [("rig-a", Some("30"), vec![example("01")]), ("rig-b", Some("31"), vec![])];
        let mut s = held(&seats, 1);
        s.rigs.get_mut("rig-b").unwrap().round = 0;
        assert_eq!(plan_failure_held(&mut s, &Bounds::default(), 1), FailureStep::Idle);
        assert!(!s.stuck);
        // Out of runs, budget-out or dropped out, it can never run in the round.
        let spends: [fn(&mut RunState); 3] = [|r| r.runs = MAX_RUNS, |r| r.budget_out = true, |r| r.dropout = true];
        for spent in spends {
            let mut t = s.clone();
            spent(t.rigs.get_mut("rig-b").unwrap());
            assert!(matches!(plan_failure_held(&mut t, &Bounds::default(), 1), FailureStep::Stuck(_)));
        }
    }

    #[test]
    fn on_a_held_part_two_lines_agreeing_inside_the_bounds_are_not_stuck_and_outside_them_are() {
        let seats = [("rig-a", Some("30"), vec![]), ("rig-b", Some("30"), vec![])];
        let mut inside = held(&seats, 1);
        assert_eq!(plan_failure_held(&mut inside, &Bounds::default(), 1), FailureStep::Idle);
        assert!(!inside.stuck);
        let mut outside = held(&seats, 1);
        let bounds = Bounds::parse("too_high = [\"30\"]\n").unwrap();
        assert!(matches!(plan_failure_held(&mut outside, &bounds, 1), FailureStep::Stuck(_)));
        let mut none = PartState::default();
        assert_eq!(plan_failure_held(&mut none, &Bounds::default(), 1), FailureStep::Idle, "no line has run");
    }

    /// rig-a and rig-b share a model; rig-e runs another.
    fn two_models() -> Quorum {
        let models = [("rig-a", "claude-opus-5-5"), ("rig-b", "claude-opus-5-5"), ("rig-e", "kimi-k3")];
        Quorum::TwoModels(models.iter().map(|(r, m)| (r.to_string(), m.to_string())).collect())
    }

    #[test]
    fn on_a_held_part_with_an_empty_suite_a_pair_on_one_model_is_stuck_once_every_line_has_run_naming_its_model() {
        let seats = [("rig-a", Some("30"), vec![]), ("rig-b", Some("30"), vec![]), ("rig-e", Some("31"), vec![])];
        let mut s = held(&seats, 1);
        s.empty_suite = true;
        let FailureStep::Stuck(body) = plan_failure_held_under(&mut s, &Bounds::default(), 1, &two_models()) else {
            panic!("expected Stuck")
        };
        assert!(body.starts_with(STUCK_HEADLINE) && body.contains("feedback round 1"), "{body}");
        assert!(body.contains("no two lines on different models agree"), "{body}");
        assert!(body.contains("rig-a, rig-b agree on `30`, all on claude-opus-5-5"), "{body}");
        assert!(s.stuck);
        assert_eq!(plan_failure_held_under(&mut s, &Bounds::default(), 1, &two_models()), FailureStep::Idle, "said once");

        let mut any = held(&seats, 1);
        assert_eq!(plan_failure_held_under(&mut any, &Bounds::default(), 1, &Quorum::AnyTwo), FailureStep::Idle, "any two lines");
        let mut waiting = held(&seats, 1);
        waiting.rigs.get_mut("rig-e").unwrap().round = 0;
        assert_eq!(plan_failure_held_under(&mut waiting, &Bounds::default(), 1, &two_models()), FailureStep::Idle, "rig-e can still run");
        let joined = [("rig-a", Some("30"), vec![]), ("rig-b", Some("30"), vec![]), ("rig-e", Some("30"), vec![])];
        let mut met = held(&joined, 1);
        assert_eq!(plan_failure_held_under(&mut met, &Bounds::default(), 1, &two_models()), FailureStep::Idle, "two models agree");
    }
}

#[cfg(test)]
mod quorum_tests {
    use super::*;

    /// The lines' models as `config/rigs.toml` names them: rig-a and rig-b share one.
    fn two_models() -> Quorum {
        let models = [("rig-a", "claude-opus-5-5"), ("rig-b", "claude-opus-5-5"), ("rig-e", "kimi-k3"), ("rig-f", "glm-5.4")];
        Quorum::TwoModels(models.iter().map(|(r, m)| (r.to_string(), m.to_string())).collect())
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Each line's last answer, after one run each, none failing a case.
    fn answered(seats: &[(&str, &str)]) -> PartState {
        let names: Vec<String> = seats.iter().map(|(rig, _)| rig.to_string()).collect();
        let mut s = PartState::after_first_pass(&names);
        for (rig, answer) in seats {
            s.rigs.get_mut(*rig).unwrap().answer = Some(answer.to_string());
        }
        s
    }

    fn picks(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, r)| (a.to_string(), r.to_string())).collect()
    }

    #[test]
    fn lines_on_one_model_fall_short_of_two_models_and_any_two_lines_meet_any_two() {
        let q = two_models();
        assert!(!q.met(&strings(&["rig-a", "rig-b"])), "one model");
        assert!(q.met(&strings(&["rig-a", "rig-e"])));
        assert!(q.met(&strings(&["rig-a", "rig-b", "rig-f"])));
        assert!(!q.met(&strings(&["rig-a", "rig-x"])), "a line the config does not hold names no model");
        assert!(Quorum::AnyTwo.met(&strings(&["rig-a", "rig-b"])));
    }

    #[test]
    fn under_two_models_a_pair_on_one_model_waits_until_a_line_on_another_model_prints_its_answer() {
        let quiet = PartThread::default();
        let pair = answered(&[("rig-a", "42"), ("rig-b", "42"), ("rig-e", "7")]);
        assert!(to_comment_under(&pair, &Bounds::default(), &quiet, &[], &two_models()).is_empty());
        assert_eq!(
            to_comment_under(&pair, &Bounds::default(), &quiet, &[], &Quorum::AnyTwo),
            picks(&[("42", "rig-a"), ("42", "rig-b")]),
            "any two lines count where the quorum allows it"
        );
        let joined = answered(&[("rig-a", "42"), ("rig-b", "42"), ("rig-e", "42")]);
        assert_eq!(
            to_comment_under(&joined, &Bounds::default(), &quiet, &[], &two_models()),
            picks(&[("42", "rig-a"), ("42", "rig-b"), ("42", "rig-e")])
        );
        let out = Bounds::parse("too_high = [\"42\"]\n").unwrap();
        assert!(to_comment_under(&joined, &out, &quiet, &[], &two_models()).is_empty(), "outside the bounds");
    }

    #[test]
    fn a_running_line_on_another_model_counts_toward_two_models_through_its_earlier_answer() {
        let s = answered(&[("rig-a", "42"), ("rig-b", "42"), ("rig-e", "42")]);
        let running = strings(&["rig-e"]);
        assert_eq!(
            to_comment_under(&s, &Bounds::default(), &PartThread::default(), &running, &two_models()),
            picks(&[("42", "rig-a"), ("42", "rig-b")])
        );
    }

    #[test]
    fn on_an_empty_suite_a_pair_on_one_model_is_stuck_once_naming_its_lines_and_their_model() {
        let mut s = answered(&[("rig-a", "42"), ("rig-b", "42"), ("rig-e", "7"), ("rig-f", "9")]);
        s.empty_suite = true;
        let FailureStep::Stuck(body) = plan_failure_under(&mut s, false, &two_models()) else { panic!("expected Stuck") };
        assert!(body.starts_with(STUCK_HEADLINE), "{body}");
        assert!(body.contains("no two lines on different models agree on an answer"), "{body}");
        assert!(body.contains("rig-a, rig-b agree on `42`, all on claude-opus-5-5"), "{body}");
        assert!(body.contains("rig-e: last answer `7`"), "{body}");
        assert!(s.stuck);
        assert_eq!(plan_failure_under(&mut s, false, &two_models()), FailureStep::Idle, "said once");
    }

    #[test]
    fn on_an_empty_suite_a_pair_on_two_models_is_not_stuck_nor_any_pair_under_any_two() {
        let mut s = answered(&[("rig-a", "42"), ("rig-e", "42"), ("rig-f", "9")]);
        s.empty_suite = true;
        assert_eq!(plan_failure_under(&mut s, false, &two_models()), FailureStep::Idle);
        assert!(!s.stuck);
        let mut same = answered(&[("rig-a", "42"), ("rig-b", "42")]);
        same.empty_suite = true;
        assert_eq!(plan_failure_under(&mut same, true, &Quorum::AnyTwo), FailureStep::Idle);
        assert!(!same.stuck);
    }

    #[test]
    fn a_stuck_comment_names_no_shared_model_where_the_quorum_was_met_or_is_any_two() {
        let mut s = answered(&[("rig-a", "41"), ("rig-b", "43"), ("rig-e", "44")]);
        s.empty_suite = true;
        let FailureStep::Stuck(body) = plan_failure_under(&mut s, false, &two_models()) else { panic!("expected Stuck") };
        assert!(!body.contains(" agree on `"), "no two lines agree: {body}");
        let mut any = answered(&[("rig-a", "41"), ("rig-b", "43")]);
        any.empty_suite = true;
        let FailureStep::Stuck(body) = plan_failure_under(&mut any, false, &Quorum::AnyTwo) else { panic!("expected Stuck") };
        assert!(body.contains("no two rigs agree on an answer"), "{body}");
        assert!(!body.contains("claude-opus-5-5"), "{body}");
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    fn rigs() -> Vec<String> {
        ["rig-a", "rig-b", "rig-c"].iter().map(|r| r.to_string()).collect()
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_hold_file_names_one_line_per_line_and_skips_comments_and_blanks() {
        assert_eq!(held_lines("rig-b\n", &rigs()), (strings(&["rig-b"]), vec![]));
        let text = "# rig-a would be held if comments counted\n\n  # rig-c\n  rig-c  \nrig-b\n\n\t\nrig-c\n# end";
        assert_eq!(held_lines(text, &rigs()), (strings(&["rig-c", "rig-b"]), vec![]), "trimmed, in order, each once");
        assert_eq!(held_lines("", &rigs()), (vec![], vec![]));
        assert_eq!(held_lines("rig-a\r\nrig-b", &rigs()), (strings(&["rig-a", "rig-b"]), vec![]), "CRLF and no final newline");
    }

    #[test]
    fn a_name_the_rig_config_does_not_hold_is_unknown() {
        assert_eq!(held_lines("rig-z\nrig-b\nrig-z\nRIG-A\n", &rigs()), (strings(&["rig-b"]), strings(&["rig-z", "RIG-A"])));
        assert_eq!(held_lines("rig-b # why\n", &rigs()), (vec![], strings(&["rig-b # why"])), "a comment is a line of its own");
    }
}
