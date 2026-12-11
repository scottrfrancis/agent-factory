//! The `aoc-gate` helper on hasami. It takes no free arguments: `build`
//! checks the next build result in the factory repo, and `puzzle` checks the
//! next puzzle result in the data repo. One pass per run. It wires the real
//! clean container (Docker with the toolchain image and no network), `gh`,
//! git and `aoc-intake part2 DD` (with the part 1 issue's day) into the library, and prints
//! one validated word: the verdict, `idle`, `stopped`, `merge-failed` or `failed`. After each
//! pass it rewrites `~/af/status/` for the Control Tower: the line, the job's
//! last run, and the checked item's state from the verdict word.
//! A dry-run issue (docs/plan.md#dry-run) is judged against the known answer
//! in the data repo's `answers.json`, sends nothing to AoC, runs
//! `aoc-intake dryrun-part2 YYYY DD` after part 1, and leaves the calendar alone.
//! A rerun issue, labelled `rerun` (docs/plan.md#gate), is judged against the
//! answer the ledger records as accepted, sends nothing to AoC, and runs
//! `aoc-intake rerun DD 2` after part 1, followed by the rigs its `rig:<name>`
//! labels name in their order when it is limited to named rigs (B-56).
//! Before it takes a pending result, a puzzle pass finishes every accepted
//! part whose steps after acceptance the ledger does not all mark done, from
//! its issue, open or closed, with no request to AoC. A failed merge holds
//! back none of the steps after it and is retried on later passes, and a pass
//! whose only failure was a merge prints `merge-failed`. A puzzle run holds its own lock,
//! `state/gate-puzzle.lock` under `AF_HOME`, from before it lists an issue until it exits (B-96).
//!
//! Environment, from `~/.config/agent-factory/env`: `GH_TOKEN` (the bot
//! account), `AOC_SESSION` and `AOC_USER_AGENT` for the puzzle path, and
//! optionally `AF_HOME` (default `~/af`, which holds `STOP`, the ledger, the
//! record and the intake cache), `AF_TOOLCHAIN_IMAGE` (default
//! `af-toolchain:stage0`, the factory's image, for build issues only),
//! `AF_PUZZLE_TOOLCHAIN_IMAGE` (default `af-puzzle-toolchain:stage0`, the
//! puzzle image whose vendored crates are the rigs' allowlist, for every
//! puzzle and dry-run container, as the controller uses it) and
//! `AOC_INTAKE_BIN` (default `aoc-intake`).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aoc_client::{Client, Curl, Fetch, Request, Response};
use aoc_gate::status::{Checked, report};
use aoc_gate::{
    BuildChecks, BuildJob, Change, ChangeKind, Checkout, DryRunIntake, DryRunJob, Error, Gate, Github, Intake,
    MERGE_FAILED, Mutant, PuzzleJob, RerunIntake, RunOutput, Sandbox, ThreadComment, known_answer, other_candidates,
    pending_result,
};
use factory_core::thread::rig_labels;
use factory_core::{BuildIssue, HASAMI_ACCOUNT, PuzzleIssue, SCOTT_ACCOUNT};
use serde_json::Value;

const FACTORY_REPO: &str = "scottrfrancis/agent-factory";
const DATA_REPO: &str = "scottrfrancis/agent-factory-data";
/// The label `aoc-intake rerun DD P` gives a rerun's issue (docs/plan.md#gate).
const RERUN_LABEL: &str = "rerun";
const DEFAULT_IMAGE: &str = "af-toolchain:stage0";
/// The puzzle toolchain image, whose vendored crates are the rigs' allowlist.
const DEFAULT_PUZZLE_IMAGE: &str = "af-puzzle-toolchain:stage0";
/// The runtime limit for a puzzle binary on the gate's input.
const RUN_LIMIT: Duration = Duration::from_secs(60);
/// Memory for a solution binary's container, in MiB.
const RUN_MEMORY_MB: u64 = 4096;
/// The most output read from a solution binary.
const OUTPUT_CAP: u64 = 1024 * 1024;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The puzzle pass's lock lives to the end of `main`, so it is released after the word.
    let mut held = None;
    let result = match args.as_slice() {
        [a] if a == "build" => run_build(),
        [a] if a == "puzzle" => run_puzzle(&mut held),
        _ => {
            println!("usage");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(word) => {
            println!("{word}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            // Errors carry commands and statuses, never puzzle text or pages.
            eprintln!("{e}");
            println!("failed");
            ExitCode::FAILURE
        }
    }
}

struct Env {
    af: PathBuf,
    /// The factory's toolchain image: build issues only.
    image: String,
    /// The puzzle toolchain image: every puzzle and dry-run container.
    puzzle_image: String,
}

fn env() -> Result<Env, Error> {
    let home = std::env::var("HOME").map_err(|_| host("HOME is not set"))?;
    let af = std::env::var("AF_HOME").map_or_else(|_| Path::new(&home).join("af"), PathBuf::from);
    let image = std::env::var("AF_TOOLCHAIN_IMAGE").unwrap_or_else(|_| DEFAULT_IMAGE.to_string());
    let puzzle_image =
        std::env::var("AF_PUZZLE_TOOLCHAIN_IMAGE").unwrap_or_else(|_| DEFAULT_PUZZLE_IMAGE.to_string());
    Ok(Env { af, image, puzzle_image })
}

fn run_build() -> Result<String, Error> {
    let env = env()?;
    let started = Instant::now();
    let mut checked = None;
    let result = build_pass(&env, &mut checked);
    show(&env.af, "af-gate-build", &result, checked, started);
    result
}

fn build_pass(env: &Env, checked: &mut Option<(Checked, String)>) -> Result<String, Error> {
    let gate = Gate::new(env.af.clone());
    if poller::stop_requested(&env.af) {
        return Ok("stopped".into());
    }
    let issues = list_issues(FACTORY_REPO, "build", "open")?;
    for issue in issues {
        let Ok(body) = BuildIssue::parse(&issue.author, &issue.body) else { continue };
        let Some(result) = pending_result(&issue.comments) else { continue };
        if result.kind != "build" {
            continue;
        }
        let job = BuildJob { issue: issue.number, id: body.id.clone(), title: issue.title.clone(), result };
        let work = workdir(&env.af, &format!("{}", job.id))?;
        let checks = GitChecks::prepare(&work, &env.image, &job)?;
        let gh = GhGithub { repo: FACTORY_REPO, retries_merge: false };
        let out = gate.check_build(&checks, &gh, &job)?;
        if let Some(v) = &out.verdict {
            *checked = Some((Checked::Build(job.id.clone()), v.result.clone()));
        }
        let _ = fs::remove_dir_all(&work);
        return Ok(word(out.verdict.as_ref().map(|v| v.result.as_str()), out.stopped, false));
    }
    Ok("idle".into())
}

fn run_puzzle(held: &mut Option<fs::File>) -> Result<String, Error> {
    let env = env()?;
    *held = Some(puzzle_lock(&env.af)?);
    let started = Instant::now();
    let mut checked = None;
    // One listing of every state serves the pass and the nights report: an
    // accepted part's merge is retried after its issue is closed.
    let (result, issues) = match list_issues(DATA_REPO, "puzzle", "all") {
        Ok(issues) => (puzzle_pass(&env, &issues, &mut checked), Some(issues)),
        Err(_) if poller::stop_requested(&env.af) => (Ok("stopped".to_string()), None),
        Err(e) => (Err(e), None),
    };
    show(&env.af, "af-gate-puzzle", &result, checked, started);
    if let Some(issues) = &issues {
        show_nights(&env.af, issues);
    }
    result
}

/// Takes the puzzle gate's own exclusive lock, `$AF_HOME/state/gate-puzzle.lock`, waiting while
/// another run holds it (B-96). A pass reads the ledger for an accepted answer and only then
/// submits, so two runs at once could both read the ledger before either writes `accepted`, and
/// both submit the part. The lock is taken before any issue is listed and held until the word is
/// printed, so a second run reads the ledger as the first left it. It is a different file from
/// the scripts' `/tmp/af-gate-puzzle.lock`, so a caller that still wraps the gate in `flock`
/// cannot deadlock against it. The file is created when missing and never deleted: the kernel
/// releases the lock when the process ends, so a crashed run leaves no stale lock.
fn puzzle_lock(af: &Path) -> Result<fs::File, Error> {
    let dir = af.join("state");
    fs::create_dir_all(&dir).map_err(|e| host(&format!("{}: {e}", dir.display())))?;
    let path = dir.join("gate-puzzle.lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| host(&format!("{}: {e}", path.display())))?;
    lock.lock().map_err(|e| host(&format!("{}: {e}", path.display())))?;
    Ok(lock)
}

fn puzzle_pass(env: &Env, issues: &[Issue], checked: &mut Option<(Checked, String)>) -> Result<String, Error> {
    let gate = Gate::new(env.af.clone());
    if poller::stop_requested(&env.af) {
        return Ok("stopped".into());
    }
    let merge_failed = finish_accepted(&gate, issues)?;
    for issue in issues.iter().filter(|i| i.open) {
        let Ok((body, dry)) = PuzzleIssue::parse_marked(&issue.author, &issue.body) else { continue };
        let Some(result) = pending_result(&issue.comments) else { continue };
        if result.kind != "puzzle" || result.part != Some(body.part) {
            continue;
        }
        if dry {
            let out = dry_run_pass(env, &gate, issue, &body, result, checked)?;
            return Ok(word(out.verdict.as_ref().map(|v| v.result.as_str()), out.stopped, merge_failed));
        }
        let input_path = env.af.join("cache/aoc/2026").join(format!("day-{:02}", body.day)).join("input.txt");
        let input = fs::read_to_string(&input_path).map_err(|e| host(&format!("{}: {e}", input_path.display())))?;
        let others = other_candidates(&issue.comments, body.part, &result.rig);
        let job = PuzzleJob { issue: issue.number, day: body.day, part: body.part, result, input, limit: RUN_LIMIT, others };
        let work = workdir(&env.af, &format!("day-{:02}", body.day))?;
        git(&work, &["clone", "-q", &format!("https://github.com/{DATA_REPO}.git"), "."])?;
        let sandbox = DockerSandbox { repo: work.clone(), image: env.puzzle_image.clone(), issue: body.clone() };
        let gh = GhGithub { repo: DATA_REPO, retries_merge: true };
        let out = if issue.labels.iter().any(|l| l == RERUN_LABEL) {
            // A rerun never contacts AoC: its client refuses every request.
            let client = Client::new(NoFetch, "", "agent-factory-gate rerun");
            // A rerun limited to named rigs opens part 2's for the same rigs (B-56).
            let rigs = rig_labels(&issue.labels).map_err(|e| Error::Invalid(e.to_string()))?;
            gate.check_rerun_rigs(&client, &sandbox, &gh, &IntakeBin, &job, &rigs)?
        } else {
            let client = Client::new(Curl, &required("AOC_SESSION")?, &required("AOC_USER_AGENT")?);
            gate.check_puzzle(&client, &sandbox, &gh, &IntakeBin, &job)?
        };
        if let Some(v) = &out.verdict {
            *checked = Some((Checked::Part { day: body.day, part: body.part }, v.result.clone()));
        }
        let _ = fs::remove_dir_all(&work);
        return Ok(word(out.verdict.as_ref().map(|v| v.result.as_str()), out.stopped, merge_failed || out.merge_failed));
    }
    Ok(word(None, false, merge_failed))
}

/// Finishes every accepted part whose steps after acceptance the ledger does
/// not all mark done (docs/plan.md#gate), from the result on its issue, open
/// or closed, that names the accepted commit. It sends nothing to AoC and
/// starts no container. Returns whether a merge failed.
fn finish_accepted(gate: &Gate, issues: &[Issue]) -> Result<bool, Error> {
    let gh = GhGithub { repo: DATA_REPO, retries_merge: true };
    let mut merge_failed = false;
    for issue in issues {
        if issue.labels.iter().any(|l| l == RERUN_LABEL) {
            continue;
        }
        let Ok((body, false)) = PuzzleIssue::parse_marked(&issue.author, &issue.body) else { continue };
        let Some(result) = gate.unfinished_result(body.day, body.part, &issue.comments) else { continue };
        let job = PuzzleJob {
            issue: issue.number,
            day: body.day,
            part: body.part,
            result,
            input: String::new(),
            limit: RUN_LIMIT,
            others: Vec::new(),
        };
        merge_failed |= gate.finish_accepted(&gh, &IntakeBin, &job)?.merge_failed;
    }
    Ok(merge_failed)
}

/// A dry-run issue (docs/plan.md#dry-run): the input and the known answers
/// come from the data repo's `dryrun/YYYY/day-NN/`, and the verdict comes
/// from the known answer. Nothing goes to AoC, so the client refuses every
/// request, and the Control Tower's calendar is left to the live parts.
fn dry_run_pass(
    env: &Env,
    gate: &Gate,
    issue: &Issue,
    body: &PuzzleIssue,
    result: factory_core::ResultComment,
    checked: &mut Option<(Checked, String)>,
) -> Result<aoc_gate::PuzzleOutcome, Error> {
    let year: u16 = body
        .input
        .split('/')
        .nth(1)
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| host("dry run: no year in the input path"))?;
    let work = workdir(&env.af, &format!("dryrun-{year}-day-{:02}", body.day))?;
    git(&work, &["clone", "-q", &format!("https://github.com/{DATA_REPO}.git"), "."])?;
    let read = |path: &str| fs::read_to_string(work.join(path)).map_err(|e| host(&format!("{path}: {e}")));
    let input = read(&body.input)?;
    let answers_path = format!("dryrun/{year}/day-{:02}/answers.json", body.day);
    let known = known_answer(&read(&answers_path)?, body.part)?;
    let others = other_candidates(&issue.comments, body.part, &result.rig);
    let job = PuzzleJob { issue: issue.number, day: body.day, part: body.part, result, input, limit: RUN_LIMIT, others };
    let sandbox = DockerSandbox { repo: work.clone(), image: env.puzzle_image.clone(), issue: body.clone() };
    let client = Client::new(NoFetch, "", "agent-factory-gate dry run");
    let gh = GhGithub { repo: DATA_REPO, retries_merge: false };
    let out = gate.check_dry_run(&client, &sandbox, &gh, &DryIntakeBin, &DryRunJob { job, year, known })?;
    if let Some(v) = &out.verdict {
        *checked = Some((Checked::DryRun { year, day: body.day, part: body.part }, v.result.clone()));
    }
    let _ = fs::remove_dir_all(&work);
    Ok(out)
}

/// The fetcher of a dry run and a rerun: it refuses every request.
struct NoFetch;

impl Fetch for NoFetch {
    fn send(&self, _request: &Request) -> Result<Response, aoc_client::Error> {
        Err(aoc_client::Error::Transport("a dry run or a rerun sends no request".to_string()))
    }
}

/// Writes the pass to `~/af/status/` for the Control Tower, best effort.
fn show(af: &Path, job: &str, result: &Result<String, Error>, checked: Option<(Checked, String)>, started: Instant) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let verdict = checked.as_ref().map(|(c, w)| (c, w.as_str()));
    report(af, now, job, result.is_ok(), verdict, started.elapsed().as_secs_f64());
}

/// Rewrites `nights` in `~/af/status/` from every live puzzle issue's verdicts, best effort.
fn show_nights(af: &Path, issues: &[Issue]) {
    let days: Vec<(u8, &[ThreadComment])> = issues
        .iter()
        .filter_map(|i| match PuzzleIssue::parse_marked(&i.author, &i.body) {
            Ok((body, false)) => Some((body.day, i.comments.as_slice())),
            _ => None,
        })
        .collect();
    aoc_gate::status::report_nights(af, aoc_gate::status::nights_from_threads(&days));
}

/// A verdict word from the fixed list, or `stopped` or `idle`. A pass whose
/// only failure was a merge prints `merge-failed` in place of the verdict
/// word, which is already on the issue, so the failed merge is not missed.
fn word(verdict: Option<&str>, stopped: bool, merge_failed: bool) -> String {
    match verdict {
        _ if merge_failed && !stopped => MERGE_FAILED.into(),
        Some(w) if factory_core::thread::VERDICT_RESULTS.contains(&w) && !stopped => w.to_string(),
        Some(w) if factory_core::thread::VERDICT_RESULTS.contains(&w) => format!("{w} stopped"),
        _ if stopped => "stopped".into(),
        _ => "idle".into(),
    }
}

// ---------- issues ----------

struct Issue {
    number: u64,
    /// The issue's state is `OPEN`. Only an open issue's pending result is taken.
    open: bool,
    title: String,
    author: String,
    body: String,
    labels: Vec<String>,
    comments: Vec<ThreadComment>,
}

fn list_issues(repo: &str, label: &str, state: &str) -> Result<Vec<Issue>, Error> {
    let text = cmd(
        "gh",
        &[
            "issue", "list", "--repo", repo, "--label", label, "--state", state, "--limit", "200", "--json",
            "number,title,body,author,labels,comments,state",
        ],
        None,
        None,
    )?;
    parse_issues(&text)
}

fn parse_issues(text: &str) -> Result<Vec<Issue>, Error> {
    let v: Value = serde_json::from_str(text).map_err(|e| host(&format!("gh issue list: {e}")))?;
    let login = |v: &Value| v["author"]["login"].as_str().unwrap_or_default().to_string();
    let mut issues: Vec<Issue> = v
        .as_array()
        .ok_or_else(|| host("gh issue list: not an array"))?
        .iter()
        .filter_map(|i| {
            Some(Issue {
                number: i["number"].as_u64()?,
                open: i["state"].as_str() == Some("OPEN"),
                title: i["title"].as_str()?.to_string(),
                author: login(i),
                body: i["body"].as_str()?.to_string(),
                labels: i["labels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["name"].as_str().map(str::to_string))
                    .collect(),
                comments: i["comments"]
                    .as_array()?
                    .iter()
                    .map(|c| ThreadComment { author: login(c), body: c["body"].as_str().unwrap_or_default().to_string() })
                    .collect(),
            })
        })
        .collect();
    issues.sort_by_key(|i| i.number);
    // Only the expected accounts open these issues.
    issues.retain(|i| i.author == SCOTT_ACCOUNT || i.author == HASAMI_ACCOUNT);
    Ok(issues)
}

// ---------- GitHub ----------

struct GhGithub {
    repo: &'static str,
    /// A live puzzle part's merge is retried on later passes until it
    /// succeeds or the PR is closed (docs/plan.md#gate): the open PR an
    /// earlier pass opened is reused, and a PR a person merged or closed
    /// leaves nothing to merge. A build's or a dry run's merge always opens
    /// a PR.
    retries_merge: bool,
}

impl Github for GhGithub {
    fn post_comment(&self, issue: u64, body: &str) -> Result<(), Error> {
        cmd("gh", &["issue", "comment", &issue.to_string(), "--repo", self.repo, "--body-file", "-"], None, Some(body))
            .map(drop)
    }

    fn merge_pr(&self, branch: &str, title: &str) -> Result<(), Error> {
        let pr = if self.retries_merge { self.branch_pr(branch)? } else { Pr::Absent };
        let url = match pr {
            Pr::Open(url) => url,
            Pr::Closed => return Ok(()),
            Pr::Absent => self.create_pr(branch, title)?,
        };
        // The error names the branch and the PR, which the gate's record logs.
        cmd("gh", &["pr", "merge", &url, "--repo", self.repo, "--squash", "--delete-branch"], None, None)
            .map(drop)
            .map_err(|_| host(&format!("gh pr merge failed: {url} from {branch}")))
    }

    fn close_issue(&self, issue: u64) -> Result<(), Error> {
        cmd("gh", &["issue", "close", &issue.to_string(), "--repo", self.repo], None, None).map(drop)
    }

    fn open_issue(&self, title: &str, body: &str) -> Result<(), Error> {
        cmd("gh", &["issue", "create", "--repo", self.repo, "--title", title, "--body-file", "-"], None, Some(body))
            .map(drop)
    }
}

impl GhGithub {
    /// Opens a PR of the branch and returns its URL.
    fn create_pr(&self, branch: &str, title: &str) -> Result<String, Error> {
        let body = "Checked by the gate in its own clean container.";
        let url = cmd(
            "gh",
            &["pr", "create", "--repo", self.repo, "--base", "main", "--head", branch, "--title", title, "--body-file", "-"],
            None,
            Some(body),
        )?;
        let url = url.lines().last().unwrap_or_default().trim().to_string();
        if !url.starts_with("https://github.com/") {
            return Err(host("gh pr create printed no PR URL"));
        }
        Ok(url)
    }

    /// The newest PR whose head is the branch, in any state.
    fn branch_pr(&self, branch: &str) -> Result<Pr, Error> {
        let text = cmd(
            "gh",
            &["pr", "list", "--repo", self.repo, "--head", branch, "--state", "all", "--json", "url,state", "--limit", "1"],
            None,
            None,
        )?;
        parse_pr(&text)
    }
}

/// A branch's newest PR.
#[derive(Debug, PartialEq)]
enum Pr {
    /// None yet: the gate opens one.
    Absent,
    /// Open, with its URL: an earlier pass opened it and its merge failed.
    Open(String),
    /// Merged or closed, by the gate or a person: nothing is left to merge.
    Closed,
}

/// Reads `gh pr list --json url,state`. No output, or an empty list, is no
/// PR yet; `gh pr create` still refuses a second open PR of a branch.
fn parse_pr(text: &str) -> Result<Pr, Error> {
    if text.trim().is_empty() {
        return Ok(Pr::Absent);
    }
    let v: Value = serde_json::from_str(text).map_err(|e| host(&format!("gh pr list: {e}")))?;
    let Some(pr) = v.as_array().ok_or_else(|| host("gh pr list: not an array"))?.first() else {
        return Ok(Pr::Absent);
    };
    match pr["state"].as_str() {
        Some("OPEN") => match pr["url"].as_str() {
            Some(url) if url.starts_with("https://github.com/") => Ok(Pr::Open(url.to_string())),
            _ => Err(host("gh pr list: no PR URL")),
        },
        Some("MERGED" | "CLOSED") => Ok(Pr::Closed),
        _ => Err(host("gh pr list: unknown PR state")),
    }
}

// ---------- intake ----------

struct IntakeBin;

impl Intake for IntakeBin {
    fn run_part2(&self, day: u8) -> Result<(), Error> {
        // `aoc-intake part2 DD`, a fixed form with the day of the part 1
        // issue the gate answered, so a part 1 accepted after the next
        // unlock still opens its own day's part 2.
        let bin = std::env::var("AOC_INTAKE_BIN").unwrap_or_else(|_| "aoc-intake".to_string());
        cmd(&bin, &["part2", &format!("{day:02}")], None, None).map(drop)
    }
}

impl RerunIntake for IntakeBin {
    fn run_rerun(&self, day: u8, part: u8) -> Result<(), Error> {
        self.run_rerun_rigs(day, part, &[])
    }

    fn run_rerun_rigs(&self, day: u8, part: u8, rigs: &[String]) -> Result<(), Error> {
        // `aoc-intake rerun DD P RIG...`, a fixed form whose day and part the
        // gate took from a validated rerun issue, and whose rigs passed the
        // rig-name pattern; intake checks each against the rig config.
        let bin = std::env::var("AOC_INTAKE_BIN").unwrap_or_else(|_| "aoc-intake".to_string());
        let (day, part) = (format!("{day:02}"), part.to_string());
        let mut args = vec!["rerun", day.as_str(), part.as_str()];
        args.extend(rigs.iter().map(String::as_str));
        cmd(&bin, &args, None, None).map(drop)
    }
}

// ---------- the build path's checks ----------

struct GitChecks {
    work: PathBuf,
    image: String,
    base: String,
    commit: String,
}

/// Intake's dry-run part 2 path: `aoc-intake dryrun-part2 YYYY DD`, a fixed
/// form whose year and day the gate took from a validated issue.
struct DryIntakeBin;

impl DryRunIntake for DryIntakeBin {
    fn run_part2(&self, year: u16, day: u8) -> Result<(), Error> {
        let bin = std::env::var("AOC_INTAKE_BIN").unwrap_or_else(|_| "aoc-intake".to_string());
        cmd(&bin, &["dryrun-part2", &year.to_string(), &format!("{day:02}")], None, None).map(drop)
    }
}

impl GitChecks {
    /// Clones the factory repo and fetches the result's branch, which must
    /// hold the named commit.
    fn prepare(work: &Path, image: &str, job: &BuildJob) -> Result<Self, Error> {
        git(work, &["clone", "-q", &format!("https://github.com/{FACTORY_REPO}.git"), "."])?;
        git(work, &["fetch", "-q", "origin", &job.result.branch])?;
        git(work, &["merge-base", "--is-ancestor", &job.result.commit, "FETCH_HEAD"])?;
        Ok(GitChecks {
            work: work.to_path_buf(),
            image: image.to_string(),
            base: job.result.base.clone(),
            commit: job.result.commit.clone(),
        })
    }

    fn checkout(&self, checkout: Checkout, tests: &[String]) -> Result<(), Error> {
        git(&self.work, &["checkout", "-q", "-f", &self.commit])?;
        git(&self.work, &["clean", "-fdxq"])?;
        if checkout == Checkout::BaseWithTests {
            git(&self.work, &["checkout", "-q", &self.base])?;
            let mut args = vec!["checkout", "-q", self.commit.as_str(), "--"];
            args.extend(tests.iter().map(String::as_str));
            git(&self.work, &args)?;
        }
        Ok(())
    }

    /// Runs cargo in a clean container with no network over the checkout.
    fn cargo(&self, args: &[&str]) -> Result<(bool, String), Error> {
        let mount = format!("type=bind,src={},dst=/work", self.work.display());
        let mut argv = vec![
            "run", "--rm", "--network", "none", "--memory", "8g", "-e", "CARGO_NET_OFFLINE=true", "--mount", &mount,
            "--workdir", "/work", &self.image, "cargo",
        ];
        argv.extend_from_slice(args);
        status("docker", &argv, None)
    }

    /// The workspace members' directories, relative to the root.
    fn members(&self) -> Result<Option<Vec<String>>, Error> {
        let (ok, out) = self.cargo(&["metadata", "--offline", "--no-deps", "--format-version", "1"])?;
        if !ok {
            return Ok(None);
        }
        let v: Value = serde_json::from_str(&out).map_err(|e| host(&format!("cargo metadata: {e}")))?;
        let root = v["workspace_root"].as_str().unwrap_or("/work").to_string();
        Ok(Some(
            v["packages"]
                .as_array()
                .map(|ps| {
                    ps.iter()
                        .filter_map(|p| p["manifest_path"].as_str())
                        .filter_map(|m| m.strip_prefix(&format!("{root}/"))?.strip_suffix("/Cargo.toml").map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        ))
    }
}

impl BuildChecks for GitChecks {
    fn main_head(&self) -> Result<String, Error> {
        Ok(git(&self.work, &["rev-parse", "origin/main"])?.trim().to_string())
    }

    fn changes(&self, base: &str, commit: &str) -> Result<Vec<Change>, Error> {
        let out = git(&self.work, &["diff", "--no-renames", "--name-status", base, commit])?;
        out.lines()
            .map(|l| {
                let (status, path) = l.split_once('\t').ok_or_else(|| host("git diff: bad line"))?;
                let kind = match status.chars().next() {
                    Some('A') => ChangeKind::Added,
                    Some('D') => ChangeKind::Deleted,
                    _ => ChangeKind::Modified,
                };
                Ok(Change { path: path.to_string(), kind })
            })
            .collect()
    }

    fn acceptance_passes(&self, checkout: Checkout, tests: &[String]) -> Result<bool, Error> {
        self.checkout(checkout, tests)?;
        // Every acceptance test must really run: its crate must be a member.
        let Some(members) = self.members()? else { return Ok(false) };
        for t in tests {
            let Some((dir, file)) = t.split_once("/tests/") else { return Ok(false) };
            if !members.iter().any(|m| m == dir) {
                return Ok(false);
            }
            let krate = dir.trim_start_matches("crates/");
            let stem = file.trim_end_matches(".rs");
            if !self.cargo(&["test", "--offline", "-q", "-p", krate, "--test", stem])?.0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn workspace_builds(&self, commit: &str) -> Result<bool, Error> {
        debug_assert_eq!(commit, self.commit);
        self.checkout(Checkout::Commit, &[])?;
        Ok(self.cargo(&["test", "--offline", "--workspace", "-q", "--no-run"])?.0)
    }

    fn workspace_passes(&self, commit: &str) -> Result<bool, Error> {
        debug_assert_eq!(commit, self.commit);
        self.checkout(Checkout::Commit, &[])?;
        Ok(self.cargo(&["test", "--offline", "--workspace", "-q"])?.0)
    }

    /// The mutation report runs on dev, in the controller, since it decides
    /// nothing and hasami's one disk is a laptop hard drive: the gate's report
    /// is empty, and a merge never waits for `cargo mutants`.
    fn mutants(&self, _commit: &str, _crates: &[String]) -> Result<Vec<Mutant>, Error> {
        Ok(Vec::new())
    }
}

// ---------- the puzzle sandbox ----------

struct DockerSandbox {
    /// A clone of the data repo.
    repo: PathBuf,
    image: String,
    /// The part's issue, which says where each rig's crate lives: under
    /// `2026/rigs/` for a live part, `dryrun/YYYY/rigs/` for a dry run.
    issue: PuzzleIssue,
}

impl DockerSandbox {
    fn crate_dir(&self, rig: &str) -> String {
        self.issue.crate_dir(rig)
    }

    fn checkout(&self, commit: &str) -> Result<(), Error> {
        git(&self.repo, &["fetch", "-q", "origin", commit]).or_else(|_| Ok::<_, Error>(String::new()))?;
        git(&self.repo, &["checkout", "-q", "-f", commit])?;
        git(&self.repo, &["clean", "-fdq", "-e", "target/"]).map(drop)
    }

    fn cargo(&self, rig: &str, args: &[&str]) -> Result<(bool, String), Error> {
        let mount = format!("type=bind,src={},dst=/work", self.repo.display());
        let workdir = format!("/work/{}", self.crate_dir(rig));
        let mut argv = vec![
            "run", "--rm", "--network", "none", "--memory", "8g", "-e", "CARGO_NET_OFFLINE=true", "--mount", &mount,
            "--workdir", &workdir, &self.image, "cargo",
        ];
        argv.extend_from_slice(args);
        status("docker", &argv, None)
    }

    /// The host path of the crate's release binary, from `cargo metadata`.
    fn binary(&self, rig: &str) -> Result<PathBuf, Error> {
        let (ok, out) = self.cargo(rig, &["metadata", "--offline", "--no-deps", "--format-version", "1"])?;
        if !ok {
            return Err(Error::Build("cargo metadata failed".into()));
        }
        // The one binary target among the workspace's members (docs/plan.md#gate).
        let path = aoc_gate::release_binary(&out)?;
        let rel = path.strip_prefix("/work").map_err(|_| host("target outside the checkout"))?;
        Ok(self.repo.join(rel))
    }
}

impl Sandbox for DockerSandbox {
    fn build(&self, commit: &str, rig: &str) -> Result<f64, Error> {
        self.checkout(commit)?;
        let start = Instant::now();
        let (ok, _) = self.cargo(rig, &["build", "--release", "--offline"])?;
        let seconds = start.elapsed().as_secs_f64();
        if !ok {
            return Err(Error::Build(format!("cargo build failed for {rig}")));
        }
        self.binary(rig)?;
        Ok(seconds)
    }

    fn run(&self, commit: &str, rig: &str, input: &str, limit: Duration) -> Result<RunOutput, Error> {
        let binary = self.binary(rig)?;
        let case = self.repo.join(format!(".gate-case-{commit}-{rig}"));
        fs::create_dir_all(&case).map_err(|e| host(&e.to_string()))?;
        fs::write(case.join("input.txt"), input).map_err(|e| host(&e.to_string()))?;
        let name = format!("af-gate-{rig}-{}", &commit[..12.min(commit.len())]);
        let argv = acceptance::container_command(&self.image, &name, &binary, &case, RUN_MEMORY_MB, limit);
        let start = Instant::now();
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| host(&format!("docker: {e}")))?;
        let stdout = child.stdout.take().ok_or_else(|| host("no stdout"))?;
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.take(OUTPUT_CAP).read_to_end(&mut out);
            out
        });
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| host(&e.to_string()))? {
                break Some(s);
            }
            if start.elapsed() > limit {
                let stop = acceptance::container_stop_command(&name);
                let _ = Command::new(&stop[0]).args(&stop[1..]).output();
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let seconds = start.elapsed().as_secs_f64();
        let out = reader.join().unwrap_or_default();
        let _ = fs::remove_dir_all(&case);
        match status {
            None => Err(Error::Timeout(limit)),
            Some(s) if s.success() => Ok(RunOutput { stdout: String::from_utf8_lossy(&out).into_owned(), seconds }),
            // A crash prints no answer: report empty output, a mismatch.
            Some(_) => Ok(RunOutput { stdout: String::new(), seconds }),
        }
    }
}

// ---------- processes ----------

fn workdir(af: &Path, name: &str) -> Result<PathBuf, Error> {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = af.join("gate").join(format!("{name}-{ts}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| host(&format!("{}: {e}", dir.display())))?;
    Ok(dir)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Error> {
    cmd("git", args, Some(dir), None)
}

fn required(name: &str) -> Result<String, Error> {
    std::env::var(name).map_err(|_| host(&format!("{name} is not set")))
}

/// Runs a command and returns its stdout, or `Host` when it fails.
fn cmd(program: &str, args: &[&str], dir: Option<&Path>, stdin: Option<&str>) -> Result<String, Error> {
    let mut c = Command::new(program);
    c.args(args);
    if let Some(d) = dir {
        c.current_dir(d);
    }
    let (ok, out) = spawn(c, program, stdin)?;
    if ok {
        Ok(out)
    } else {
        Err(host(&format!("{program} {} failed", args.first().copied().unwrap_or_default())))
    }
}

/// Runs a command and returns whether it succeeded, with its stdout.
fn status(program: &str, args: &[&str], stdin: Option<&str>) -> Result<(bool, String), Error> {
    let mut c = Command::new(program);
    c.args(args);
    spawn(c, program, stdin)
}

fn spawn(mut c: Command, program: &str, stdin: Option<&str>) -> Result<(bool, String), Error> {
    c.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = c.spawn().map_err(|e| host(&format!("could not start {program}: {e}")))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).map_err(|e| host(&format!("{program}: {e}")))?;
    }
    let out = child.wait_with_output().map_err(|e| host(&format!("{program}: {e}")))?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn host(msg: &str) -> Error {
    Error::Host(msg.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_merge_is_the_pass_word_unless_the_line_stopped() {
        assert_eq!(word(Some("mismatch"), false, true), MERGE_FAILED);
        assert_eq!(word(Some("accepted"), false, true), MERGE_FAILED);
        assert_eq!(word(None, false, true), MERGE_FAILED);
        assert_eq!(word(Some("wrong"), true, true), "wrong stopped");
        assert_eq!(word(None, true, true), "stopped");
        assert_eq!(word(Some("mismatch"), false, false), "mismatch");
        assert_eq!(word(None, false, false), "idle");
    }

    #[test]
    fn a_branch_pr_is_absent_open_or_closed() {
        const URL: &str = "https://github.com/scottrfrancis/agent-factory-data/pull/9";
        assert_eq!(parse_pr("[]\n").unwrap(), Pr::Absent);
        assert_eq!(parse_pr("").unwrap(), Pr::Absent);
        let open = format!(r#"[{{"url":"{URL}","state":"OPEN"}}]"#);
        assert_eq!(parse_pr(&open).unwrap(), Pr::Open(URL.into()));
        for state in ["MERGED", "CLOSED"] {
            let text = format!(r#"[{{"url":"{URL}","state":"{state}"}}]"#);
            assert_eq!(parse_pr(&text).unwrap(), Pr::Closed, "{state}");
        }
        assert!(parse_pr(r#"[{"url":"http://elsewhere.example/pull/9","state":"OPEN"}]"#).is_err());
        assert!(parse_pr(&format!(r#"[{{"url":"{URL}","state":"LOCKED"}}]"#)).is_err());
        assert!(parse_pr("not json").is_err());
    }

    #[test]
    fn an_issue_is_open_only_when_its_state_says_so() {
        let issue = |n: u64, author: &str, state: &str| {
            format!(r#"{{"number":{n},"title":"t",{state}"author":{{"login":"{author}"}},"labels":[],"body":"b","comments":[]}}"#)
        };
        let text = format!(
            "[{},{},{}]",
            issue(1, SCOTT_ACCOUNT, r#""state":"OPEN","#),
            issue(2, HASAMI_ACCOUNT, r#""state":"CLOSED","#),
            issue(3, SCOTT_ACCOUNT, "")
        );
        let open: Vec<(u64, bool)> = parse_issues(&text).unwrap().iter().map(|i| (i.number, i.open)).collect();
        assert_eq!(open, vec![(1, true), (2, false), (3, false)]);
    }
}
