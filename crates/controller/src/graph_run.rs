//! A line's seat run as its graph (docs/plan.md#lines-as-graphs, ADR-0020).
//!
//! The run is a state machine over the graph's data: its state is the node about to run, the
//! feedback that node gets and how often each edge has been taken. [`walk`] makes each node's
//! session a Command, a [`NodeRun`], and hands it to a [`Session`] to execute; on dev the session
//! starts the node's container with the Docker runner, the Strategy behind every seat. When a node
//! ends, the first of its edges in the file's order whose `when` holds and whose `max` is not spent
//! is taken ([`choose_edge`]), and the edge's `keep` puts every path it does not list back as it was
//! before the node ran, with B-71's restore ([`af_remote::restore_but`]). The walk ends at
//! `inspect`, where the controller checks the seat as it checks a one-session seat; at a node with
//! no edge left to take, `no route`; or at a node stopped by the seat's wall limit or token budget,
//! which the nodes share, each starting with what the seat has left ([`left`]).
//!
//! The seat keeps one row. [`GraphRecord`] holds what the row adds: the graph's name and hash, and
//! an entry for each node run, in order, measured from that node's own stream in its own harness's
//! format and priced for its own model ([`node_entry`]).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use factory_core::classes::Classes;
use factory_core::graph::{Graph, INSPECT, Keep, Node, When, workspace_path};
use factory_core::{Rig, RigConfig};
use serde_json::{Value, json};

use crate::af_remote;
use crate::prompts::{Layers, sha256_hex};
use crate::runner::{Limits, RunResult, RunSpec, RunStatus, STDERR_FILE, STREAM_FILE, check_limits};
use crate::stream::Counters;
use crate::usage::{Prices, model_seconds_reported, usage_of, utc_rfc3339};

/// The top-level workspace paths an edge's `keep` leaves alone: `target/`, the build's output,
/// which is large and is rebuilt from the sources.
pub const UNKEPT: [&str; 1] = ["target"];
/// The file in a graph seat's run directory that holds its [`GraphRecord`].
pub const GRAPH_FILE: &str = "graph.json";
/// The directory of a graph seat's run directory that holds each node's own run directory.
pub const NODES_DIR: &str = "nodes";
/// The verdict of a seat whose last node had no edge to take.
pub const NO_ROUTE: &str = "no route";
/// The most of a file [`holds`] reads for its first line.
const FIRST_LINE_CAP: u64 = 64 * 1024;

/// A workspace as [`af_remote::snapshot_but`] reads it.
type Snapshot = BTreeMap<PathBuf, af_remote::Node>;

/// A line's graph as the controller runs it: the file's name, the SHA-256 of its bytes for the
/// row, and the graph, its nodes resolved against the rig classes (B-88), which has passed the
/// check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineGraph {
    pub name: String,
    pub sha256: String,
    pub graph: Graph,
}

impl LineGraph {
    /// Reads `graphs/<name>.toml` from the first of `config_dirs` that holds it, gives each node
    /// its class from `classes`, and checks it for the line `rig` names with its prompt files in
    /// `roots`. The error names the file and, for a graph that breaks a rule, the rule; for a node
    /// whose class `classes` lacks, the node and the class.
    pub fn load(config_dirs: &[PathBuf], roots: &[PathBuf], rig: &str, name: &str, classes: &Classes) -> Result<LineGraph, String> {
        let rel = format!("graphs/{name}.toml");
        let (path, bytes) = config_dirs
            .iter()
            .map(|d| d.join(&rel))
            .find_map(|p| fs::read(&p).ok().map(|b| (p, b)))
            .ok_or_else(|| format!("config/{rel} is missing"))?;
        let mut graph = Graph::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| format!("{}: {e}", path.display()))?;
        graph.resolve(classes).map_err(|e| format!("{}: {e}", path.display()))?;
        graph.check(rig, roots).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(LineGraph { name: name.to_string(), sha256: sha256_hex(&bytes), graph })
    }
}

/// `controller check-graphs` in `dir`: the graph of every rig in `dir/config/rigs.toml` that
/// names one, read from `dir/config/graphs/`, its nodes given their classes from
/// `dir/config/classes.toml` when there is one, and checked for that rig's line against
/// `dir/prompts/`, as the pass checks it. One line for each, `Ok` when it passes; an error when
/// the rig config or the classes cannot be read.
pub fn check_config(dir: &Path) -> Result<Vec<Result<String, String>>, String> {
    let rigs = read_rigs(dir)?;
    let classes = crate::equipment::load_classes(&[dir.join("config")])?;
    Ok(load_lines(dir, &rigs, &classes)
        .into_iter()
        .map(|(rig, line)| line.map(|l| format!("{rig}: config/graphs/{}.toml passes", l.name)).map_err(|e| format!("{rig}: {e}")))
        .collect())
}

/// `dir/config/rigs.toml`.
pub fn read_rigs(dir: &Path) -> Result<RigConfig, String> {
    let path = dir.join("config/rigs.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    RigConfig::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The graph of each rig in `rigs` that names one, by rig, read from `dir/config/graphs/` with
/// its nodes' classes from `classes`, and checked against `dir/prompts/`.
pub fn load_lines(dir: &Path, rigs: &RigConfig, classes: &Classes) -> Vec<(String, Result<LineGraph, String>)> {
    let (configs, roots) = ([dir.join("config")], [dir.join("prompts")]);
    rigs.graphs.iter().map(|(rig, name)| (rig.clone(), LineGraph::load(&configs, &roots, rig, name, classes))).collect()
}

/// A graph seat's layers for its record (B-78): those of the node its row is recorded as, from
/// `roots`, with the recipe's hash `recipe_sha256`, the whole recipe's that every line shares, so
/// the part's check that its solver seats ran one recipe compares a graph line with a one-session
/// line alike.
pub fn record_layers(roots: &[PathBuf], line: &LineGraph, recipe_sha256: &str) -> Result<Layers, String> {
    let n = line.graph.record_as();
    let mut layers = Layers::for_op(roots, &n.op, &n.harness, n.adapter())?;
    layers.hashes.recipe = recipe_sha256.to_string();
    Ok(layers)
}

/// The user prompt of the graph's node `id` for a puzzle's `(year, day, part)`, with `feedback`:
/// its `user/<harness>-<op>.md` filled as every template is.
pub fn node_prompt(roots: &[PathBuf], graph: &Graph, id: &str, (year, day, part): (u16, u8, u8), feedback: &str) -> Result<String, String> {
    let n = graph.node(id).ok_or_else(|| format!("the graph has no node {id}"))?;
    Ok(Layers::for_op(roots, &n.op, &n.harness, n.adapter())?.user_prompt(year, day, part, feedback))
}

/// One node's session, the Command the walk executes: the node, its place among the seat's
/// visits, its `{feedback}` and the limits the seat has left for it.
#[derive(Debug, Clone)]
pub struct NodeRun<'g> {
    pub visit: usize,
    pub node: &'g Node,
    pub feedback: String,
    pub limits: Limits,
}

/// The container of a node's session: the seat's, on its workspace, puzzle, network and the line's
/// key, with the node's harness, model and provider on the line's rig, and a name of its own,
/// `<seat>-<visit + 1><id>`, so each node's container is started and stopped alone.
pub fn node_spec(seat: &RunSpec, run: &NodeRun<'_>) -> RunSpec {
    let n = run.node;
    let rig = Rig { name: seat.rig.name.clone(), harness: n.harness.clone(), model: n.model.clone(), provider: n.provider.clone(), effort: None };
    RunSpec { name: format!("{}-{}{}", seat.name, run.visit + 1, n.id.to_lowercase()), rig, ..seat.clone() }
}

/// What executes a [`NodeRun`]: on dev a container on the seat's workspace; in a test, a script.
pub trait Session {
    fn execute(&mut self, run: &NodeRun<'_>) -> Result<RunResult, String>;
}

/// One node the seat ran: its id, its start and end in seconds since the Unix epoch, how its
/// session ended, and the node the edge it took leads to.
#[derive(Debug, Clone)]
pub struct Visit {
    pub node: String,
    pub started_at: f64,
    pub ended_at: f64,
    pub result: Result<RunResult, String>,
    pub edge: Option<String>,
}

/// How a walk ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// An edge to `inspect` was taken: the seat is checked.
    Inspect,
    /// A node had no edge to take.
    NoRoute,
    /// A node was stopped at the seat's wall limit or token budget, or none was left for the next.
    Stopped(RunStatus),
    /// A node's session could not run, or its workspace could not be read or put back.
    Failed(String),
}

impl End {
    /// The word [`GraphRecord`] keeps for the end.
    pub fn word(&self) -> &'static str {
        match self {
            End::Inspect => INSPECT,
            End::NoRoute => NO_ROUTE,
            End::Stopped(_) => "stopped",
            End::Failed(_) => "failed",
        }
    }
}

/// A walk's visits, in order, and how it ended.
#[derive(Debug, Clone)]
pub struct Walked {
    pub visits: Vec<Visit>,
    pub end: End,
}

impl Walked {
    /// The seat's counters: the sums over its nodes' runs, with the last node's last event.
    pub fn counters(&self) -> Counters {
        let mut c = Counters::default();
        for r in self.visits.iter().filter_map(|v| v.result.as_ref().ok()) {
            c.turns += r.counters.turns;
            c.tool_calls += r.counters.tool_calls;
            c.test_runs += r.counters.test_runs;
            c.failed_builds += r.counters.failed_builds;
            c.tokens += r.counters.tokens;
            c.red_first |= r.counters.red_first;
            c.plan_first |= r.counters.plan_first;
            c.last_event = r.counters.last_event.clone();
        }
        c
    }

    /// The seat's run as one session's would read: finished when the walk reached `inspect` or
    /// found no route, stopped as its last node was, or the error that stopped it.
    pub fn result(&self) -> Result<RunResult, String> {
        let status = match &self.end {
            End::Failed(e) => return Err(e.clone()),
            End::Stopped(s) => s.clone(),
            End::Inspect | End::NoRoute => RunStatus::Finished,
        };
        Ok(RunResult { status, counters: self.counters() })
    }
}

/// Runs the seat's graph from the node `start` on the workspace `ws`, the first node with
/// `feedback`, every node within the seat's `limits`. The graph has passed the check, so every
/// cycle holds an edge with a `max` and the walk ends.
pub fn walk(graph: &Graph, start: &str, feedback: String, ws: &Path, limits: Limits, session: &mut dyn Session) -> Walked {
    let started = Instant::now();
    let mut takes = vec![0u32; graph.edges.len()];
    let mut visits: Vec<Visit> = Vec::new();
    let mut at = start.to_string();
    let mut feedback = feedback;
    loop {
        let left = match left(&limits, started.elapsed(), tokens_used(&visits)) {
            Ok(l) => l,
            Err(status) => return Walked { visits, end: End::Stopped(status) },
        };
        let Some(node) = graph.node(&at) else {
            return Walked { visits, end: End::Failed(format!("the graph has no node {at}")) };
        };
        let before = match snapshot_for(graph, &at, ws) {
            Ok(b) => b,
            Err(e) => return Walked { visits, end: End::Failed(format!("{at}: the workspace was not read: {e}")) },
        };
        let run = NodeRun { visit: visits.len(), node, feedback: std::mem::take(&mut feedback), limits: left };
        let started_at = epoch_seconds();
        let result = session.execute(&run);
        let ended_at = epoch_seconds().max(started_at);
        let next = next_edge(graph, &at, &result, ws, &takes);
        visits.push(Visit { node: at.clone(), started_at, ended_at, result, edge: None });
        let e = match next {
            Ok(e) => e,
            Err(end) => return Walked { visits, end },
        };
        let edge = &graph.edges[e];
        takes[e] += 1;
        if let Some(v) = visits.last_mut() {
            v.edge = Some(edge.to.clone());
        }
        if let Err(err) = apply_keep(ws, before.as_ref(), &edge.keep) {
            return Walked { visits, end: End::Failed(format!("{at}: the edge to {} was not kept: {err}", edge.to)) };
        }
        if edge.to == INSPECT {
            return Walked { visits, end: End::Inspect };
        }
        at = edge.to.clone();
        feedback = edge.feedback.clone().unwrap_or_default();
    }
}

/// The limits the seat has left for its next node after `elapsed` and `used` tokens, or the
/// status that stops it, as [`check_limits`] would stop a run.
pub fn left(limits: &Limits, elapsed: Duration, used: u64) -> Result<Limits, RunStatus> {
    if let Some(status) = check_limits(limits, elapsed, used) {
        return Err(status);
    }
    Ok(Limits { wall: limits.wall - elapsed, token_budget: limits.token_budget - used })
}

/// The tokens the seat's nodes have used so far.
fn tokens_used(visits: &[Visit]) -> u64 {
    visits.iter().filter_map(|v| v.result.as_ref().ok()).map(|r| r.counters.tokens).sum()
}

/// What follows a node's run: the index of the edge to take, or how the walk ends. A node that
/// did not finish by itself takes no edge.
fn next_edge(graph: &Graph, at: &str, result: &Result<RunResult, String>, ws: &Path, takes: &[u32]) -> Result<usize, End> {
    let run = result.as_ref().map_err(|e| End::Failed(e.clone()))?;
    if run.status != RunStatus::Finished {
        return Err(End::Stopped(run.status.clone()));
    }
    choose_edge(graph, at, takes, |w| holds(w, ws, run.counters.tool_calls)).ok_or(End::NoRoute)
}

/// The first edge out of `from`, in the file's order, whose `max` is not spent by its `takes`
/// and whose `when` holds; `None` when there is none, the seat's `no route`.
pub fn choose_edge(graph: &Graph, from: &str, takes: &[u32], mut holds: impl FnMut(&When) -> bool) -> Option<usize> {
    graph
        .edges_from(from)
        .find(|(i, e)| e.max.is_none_or(|m| takes.get(*i).copied().unwrap_or(0) < m) && e.when.as_ref().is_none_or(&mut holds))
        .map(|(i, _)| i)
}

/// Whether `when` holds on the workspace as the node left it, after a session that sent
/// `tool_calls` tool calls. A file reached through a symbolic link is not there.
pub fn holds(when: &When, ws: &Path, tool_calls: u64) -> bool {
    match when {
        When::NoToolCalls => tool_calls == 0,
        When::Exists { file, exists } => present(ws, file) == *exists,
        When::FirstLine { file, line } => first_line(ws, file).is_some_and(|l| l == *line),
    }
}

/// `rel` under `root`, when it is a path inside it and no part of the way there is a symbolic
/// link.
fn in_workspace(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = workspace_path(rel)?;
    let mut p = root.to_path_buf();
    for c in rel.components() {
        p.push(c);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
    }
    Some(p)
}

fn present(ws: &Path, rel: &str) -> bool {
    in_workspace(ws, rel).is_some_and(|p| fs::symlink_metadata(p).is_ok())
}

/// The first line of the regular file `rel` in `ws`, trimmed.
fn first_line(ws: &Path, rel: &str) -> Option<String> {
    let p = in_workspace(ws, rel)?;
    if !fs::symlink_metadata(&p).ok()?.is_file() {
        return None;
    }
    let mut buf = Vec::new();
    fs::File::open(&p).ok()?.take(FIRST_LINE_CAP).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    Some(text.split('\n').next().unwrap_or_default().trim().to_string())
}

/// The workspace before the node `at` runs, when an edge out of it keeps only some paths;
/// `None` when every edge keeps all, since then nothing is put back.
fn snapshot_for(graph: &Graph, at: &str, ws: &Path) -> io::Result<Option<Snapshot>> {
    if graph.edges_from(at).all(|(_, e)| e.keep == Keep::All) {
        return Ok(None);
    }
    af_remote::snapshot_but(ws, &UNKEPT).map(Some)
}

/// Applies an edge's `keep` to the workspace a node left: with a list, every path it does not
/// name goes back to `before`, and `target/` stays as it is.
pub fn apply_keep(ws: &Path, before: Option<&Snapshot>, keep: &Keep) -> io::Result<()> {
    let Keep::Paths(paths) = keep else { return Ok(()) };
    let before = before.ok_or_else(|| io::Error::other("the workspace was not read before the node ran"))?;
    let kept: Vec<PathBuf> = paths.iter().filter_map(|p| workspace_path(p)).collect();
    af_remote::restore_but(ws, before, &kept, &UNKEPT).map(|_| ())
}

/// A rework run's workspace (B-78): copies each of `paths` from the seat's last workspace `from`
/// into the fresh `to`, a file or every regular file under a directory. A path `from` lacks, a
/// symbolic link and anything reached through one are left out. Gives the number of files copied.
pub fn copy_kept(from: &Path, to: &Path, paths: &[String]) -> io::Result<usize> {
    let mut n = 0;
    for rel in paths {
        let (Some(src), Some(dest)) = (in_workspace(from, rel), workspace_path(rel)) else { continue };
        n += copy_tree(&src, &to.join(dest))?;
    }
    Ok(n)
}

/// Copies `src`, a file or every regular file under a directory, to `dest`, leaving out symbolic
/// links and anything reached through one; a missing `src` copies nothing. Gives the number of
/// files copied. The line runner starts an item's crate with it (B-82).
pub(crate) fn copy_tree(src: &Path, dest: &Path) -> io::Result<usize> {
    let Ok(meta) = fs::symlink_metadata(src) else { return Ok(0) };
    if meta.is_file() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dest)?;
        return Ok(1);
    }
    if !meta.is_dir() {
        return Ok(0);
    }
    let mut n = 0;
    for e in fs::read_dir(src)? {
        let e = e?;
        n += copy_tree(&e.path(), &dest.join(e.file_name()))?;
    }
    Ok(n)
}

/// The run directory of the seat's `visit`th node, `nodes/<visit + 1>-<id>`, where the node's
/// prompt, stream and standard error are kept.
pub fn node_dir(run_dir: &Path, visit: usize, id: &str) -> PathBuf {
    run_dir.join(NODES_DIR).join(format!("{}-{id}", visit + 1))
}

/// Writes the seat's stream and standard error as its nodes' own, one after the other, so what
/// reads a seat's run directory reads every node of a graph seat.
pub fn gather(run_dir: &Path, walked: &Walked) -> io::Result<()> {
    for file in [STREAM_FILE, STDERR_FILE] {
        let mut all = Vec::new();
        for (k, v) in walked.visits.iter().enumerate() {
            if let Ok(bytes) = fs::read(node_dir(run_dir, k, &v.node).join(file)) {
                all.extend(bytes);
            }
        }
        fs::write(run_dir.join(file), all)?;
    }
    Ok(())
}

/// A node's entry in its seat's row: what it was (its class among it, B-88), when it ran, its tokens by type and its tool
/// calls from its own `stream` in its harness's format, its cost at its own model's `prices`
/// (null when it cannot be priced), how its session ended and the node its edge led to, or
/// null when it took none.
pub fn node_entry(node: &Node, visit: &Visit, stream: &str, prices: Option<&Prices>) -> Value {
    let (usage, priced) = usage_of(&node.harness, stream).unwrap_or_default();
    let cost = prices.and_then(|p| p.cost(&node.model, &priced).ok());
    let status = match &visit.result {
        Ok(r) => format!("{:?}", r.status),
        Err(e) => format!("failed: {e}"),
    };
    json!({
        "id": node.id, "op": node.op, "class": node.class, "harness": node.harness, "model": node.model, "provider": node.provider,
        "started_at": utc_rfc3339(visit.started_at), "ended_at": utc_rfc3339(visit.ended_at),
        "wall_seconds": (visit.ended_at - visit.started_at).max(0.0),
        "tokens_input": usage.input, "tokens_cached": usage.cache_read, "tokens_output": usage.output,
        "tokens_reasoning": usage.reasoning, "tokens_cache_write": usage.cache_write,
        "tool_calls": Counters::from_stream(stream).tool_calls,
        "model_seconds": model_seconds_reported(&node.harness, stream),
        "cost_usd": cost, "status": status, "edge": visit.edge,
    })
}

/// What a graph seat's row adds (B-78), kept in its run directory as [`GRAPH_FILE`]: the graph's
/// name and the SHA-256 of its file, how the walk ended, and each node's entry, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphRecord {
    pub name: String,
    pub sha256: String,
    pub end: String,
    pub nodes: Vec<Value>,
}

/// The row fields that are sums over a graph seat's nodes.
const SUMMED: [&str; 6] = ["tokens_input", "tokens_cached", "tokens_output", "tokens_reasoning", "tokens_cache_write", "tool_calls"];

impl GraphRecord {
    /// The record of a walk over `line`, each node measured from its stream in `run_dir`.
    pub fn of(line: &LineGraph, walked: &Walked, run_dir: &Path, prices: Option<&Prices>) -> GraphRecord {
        let nodes = walked
            .visits
            .iter()
            .enumerate()
            .filter_map(|(k, v)| {
                let node = line.graph.node(&v.node)?;
                let stream = fs::read_to_string(node_dir(run_dir, k, &v.node).join(STREAM_FILE)).unwrap_or_default();
                Some(node_entry(node, v, &stream, prices))
            })
            .collect();
        GraphRecord { name: line.name.clone(), sha256: line.sha256.clone(), end: walked.end.word().to_string(), nodes }
    }

    /// Sets each node's `harness_version` to `version_of(harness, stream)`, with the node's harness
    /// and its own stream in `run_dir`, so a line that mixes harnesses records every version.
    pub fn with_versions(mut self, run_dir: &Path, mut version_of: impl FnMut(&str, &str) -> String) -> GraphRecord {
        for (k, n) in self.nodes.iter_mut().enumerate() {
            let id = n["id"].as_str().unwrap_or_default().to_string();
            let harness = n["harness"].as_str().unwrap_or_default().to_string();
            let stream = fs::read_to_string(node_dir(run_dir, k, &id).join(STREAM_FILE)).unwrap_or_default();
            n["harness_version"] = json!(version_of(&harness, &stream));
        }
        self
    }

    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "sha256": self.sha256, "end": self.end, "nodes": self.nodes })
    }

    pub fn write(&self, run_dir: &Path) -> io::Result<()> {
        fs::write(run_dir.join(GRAPH_FILE), self.to_json().to_string())
    }

    /// The record in `run_dir`, or `None` for a one-session seat's.
    pub fn read(run_dir: &Path) -> Option<GraphRecord> {
        let v: Value = serde_json::from_str(&fs::read_to_string(run_dir.join(GRAPH_FILE)).ok()?).ok()?;
        let s = |k: &str| v[k].as_str().map(str::to_string);
        Some(GraphRecord { name: s("name")?, sha256: s("sha256")?, end: s("end")?, nodes: v["nodes"].as_array()?.clone() })
    }

    /// Whether the seat's last node had no edge to take.
    pub fn no_route(&self) -> bool {
        self.end == NO_ROUTE
    }

    /// Sets the row's `graph` and `nodes`, and its tokens, tool calls, model time and cost to the
    /// sums over its nodes. The cost is null when a node's is; the model time is null when no
    /// node's harness reported one.
    pub fn row_fields(&self, row: &mut Value) {
        row["graph"] = json!({ "name": self.name, "sha256": self.sha256 });
        row["nodes"] = json!(self.nodes);
        for k in SUMMED {
            row[k] = json!(self.nodes.iter().map(|n| n[k].as_u64().unwrap_or(0)).sum::<u64>());
        }
        let costs: Option<Vec<f64>> = self.nodes.iter().map(|n| n["cost_usd"].as_f64()).collect();
        row["cost_usd"] = costs.map_or(Value::Null, |c| json!(c.iter().sum::<f64>()));
        let model: Vec<f64> = self.nodes.iter().filter_map(|n| n["model_seconds"].as_f64()).collect();
        row["model_seconds"] = if model.is_empty() { Value::Null } else { json!(model.iter().sum::<f64>()) };
    }
}

fn epoch_seconds() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("graph-run-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn read(root: &Path, rel: &str) -> Option<String> {
        fs::read_to_string(root.join(rel)).ok()
    }

    fn graph(text: &str) -> Graph {
        Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    /// Plan, build and review on pi; the review sends the build back once while REVIEW.md asks.
    const PBR: &str = r#"
nodes = [
  { id = "B1", op = "plan",   harness = "pi", model = "coder",     provider = "litellm" },
  { id = "B2", op = "build",  harness = "pi", model = "workhorse", provider = "litellm" },
  { id = "B3", op = "review", harness = "pi", model = "glm-5.4",   provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md"] },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "B2", keep = ["REVIEW.md"], max = 1, when = { file = "REVIEW.md", first_line = "changes" }, feedback = "Fix it." },
  { from = "B3", to = "inspect", keep = "all" },
]
"#;

    const LIMITS: Limits = Limits { wall: Duration::from_secs(3600), token_budget: 1000 };

    /// What one node's scripted session does: writes and deletes files in the workspace, then
    /// ends with `status` having used `tokens` and made `tool_calls`.
    #[derive(Clone)]
    struct Step {
        status: Result<RunStatus, String>,
        tokens: u64,
        tool_calls: u64,
        writes: Vec<(&'static str, &'static str)>,
        removes: Vec<&'static str>,
    }

    impl Default for Step {
        fn default() -> Self {
            Step { status: Ok(RunStatus::Finished), tokens: 10, tool_calls: 1, writes: vec![], removes: vec![] }
        }
    }

    fn writes(w: &[(&'static str, &'static str)]) -> Step {
        Step { writes: w.to_vec(), ..Step::default() }
    }

    /// A session that plays `steps`, one per visit, and keeps what each node was given.
    struct Script {
        ws: PathBuf,
        steps: Vec<Step>,
        seen: Vec<(String, String, Limits)>,
    }

    impl Session for Script {
        fn execute(&mut self, run: &NodeRun<'_>) -> Result<RunResult, String> {
            self.seen.push((run.node.id.clone(), run.feedback.clone(), run.limits));
            let step = self.steps.get(run.visit).cloned().unwrap_or_default();
            for (rel, text) in &step.writes {
                write(&self.ws, rel, text);
            }
            for rel in &step.removes {
                fs::remove_file(self.ws.join(rel)).unwrap();
            }
            let counters = Counters { tokens: step.tokens, tool_calls: step.tool_calls, turns: 1, last_event: run.node.id.clone(), ..Counters::default() };
            step.status.map(|status| RunResult { status, counters })
        }
    }

    fn run(text: &str, start: &str, ws: &Path, limits: Limits, steps: Vec<Step>) -> (Walked, Script) {
        let g = graph(text);
        let mut s = Script { ws: ws.to_path_buf(), steps, seen: vec![] };
        let w = walk(&g, start, "first".into(), ws, limits, &mut s);
        (w, s)
    }

    fn ids(w: &Walked) -> Vec<&str> {
        w.visits.iter().map(|v| v.node.as_str()).collect()
    }

    fn edges(w: &Walked) -> Vec<Option<&str>> {
        w.visits.iter().map(|v| v.edge.as_deref()).collect()
    }

    // ---- the walk -----------------------------------------------------------------------------

    #[test]
    fn a_walk_runs_each_node_along_its_first_edge_that_holds_and_ends_at_inspect() {
        let ws = tmp("walk");
        let (w, s) = run(PBR, "B1", &ws, LIMITS, vec![]);
        assert_eq!(ids(&w), ["B1", "B2", "B3"]);
        assert_eq!(edges(&w), [Some("B2"), Some("B3"), Some(INSPECT)]);
        assert_eq!(w.end, End::Inspect);
        assert_eq!(s.seen.iter().map(|(_, f, _)| f.as_str()).collect::<Vec<_>>(), ["first", "", ""], "only the first node gets the seat's feedback");
        // Times are seconds since the Unix epoch, now: after 2026-01-01.
        assert!(w.visits.iter().all(|v| v.ended_at >= v.started_at && v.started_at > 1_767_225_600.0), "{:?}", w.visits);
    }

    #[test]
    fn a_loop_is_taken_while_its_when_holds_until_its_max_is_spent_with_its_feedback() {
        let ws = tmp("loop");
        let review = || writes(&[("REVIEW.md", "  changes \nmore\n")]);
        let (w, s) = run(PBR, "B1", &ws, LIMITS, vec![Step::default(), Step::default(), review(), Step::default(), review()]);
        assert_eq!(ids(&w), ["B1", "B2", "B3", "B2", "B3"]);
        assert_eq!(edges(&w), [Some("B2"), Some("B3"), Some("B2"), Some("B3"), Some(INSPECT)]);
        assert_eq!(s.seen[3].1, "Fix it.", "the loop's feedback reaches the build");
        assert_eq!(s.seen[4].1, "", "an edge without feedback gives none");
    }

    #[test]
    fn a_walk_may_start_at_any_node() {
        let ws = tmp("start");
        let (w, s) = run(PBR, "B2", &ws, LIMITS, vec![]);
        assert_eq!(ids(&w), ["B2", "B3"]);
        assert_eq!(s.seen[0].1, "first");
    }

    #[test]
    fn a_node_with_no_edge_to_take_ends_the_walk_with_no_route() {
        let ws = tmp("no-route");
        let text = PBR.replace(r#"{ from = "B3", to = "inspect", keep = "all" },"#, r#"{ from = "B3", to = "inspect", keep = "all", when = { tool_calls = 0 } },"#);
        let (w, _) = run(&text, "B1", &ws, LIMITS, vec![]);
        assert_eq!(ids(&w), ["B1", "B2", "B3"]);
        assert_eq!(w.end, End::NoRoute);
        assert_eq!(w.visits[2].edge, None, "the last node took none");
        assert_eq!(w.result().unwrap().status, RunStatus::Finished);
    }

    #[test]
    fn a_node_that_is_stopped_takes_no_edge_and_the_walk_ends_as_it_was_stopped() {
        let ws = tmp("stopped");
        let stopped = Step { status: Ok(RunStatus::WallClock), ..Step::default() };
        let (w, _) = run(PBR, "B1", &ws, LIMITS, vec![Step::default(), stopped]);
        assert_eq!(ids(&w), ["B1", "B2"]);
        assert_eq!((w.end.clone(), w.visits[1].edge.clone()), (End::Stopped(RunStatus::WallClock), None));
        assert_eq!(w.result().unwrap().status, RunStatus::WallClock);
    }

    #[test]
    fn a_session_that_cannot_run_ends_the_walk_failed() {
        let ws = tmp("failed");
        let failed = Step { status: Err("docker: gone".into()), ..Step::default() };
        let (w, _) = run(PBR, "B1", &ws, LIMITS, vec![failed]);
        assert_eq!(w.end, End::Failed("docker: gone".into()));
        assert_eq!(w.result().unwrap_err(), "docker: gone");
    }

    #[test]
    fn the_nodes_share_the_seats_token_budget_each_starting_with_what_is_left() {
        let ws = tmp("budget");
        let spend = |tokens| Step { tokens, ..Step::default() };
        let (w, s) = run(PBR, "B1", &ws, LIMITS, vec![spend(600), spend(400), spend(1)]);
        assert_eq!(s.seen[0].2.token_budget, 1000);
        assert_eq!(s.seen[1].2.token_budget, 400);
        assert_eq!(s.seen[2].2.token_budget, 0, "at the budget, the next node starts with nothing");
        assert_eq!(ids(&w), ["B1", "B2", "B3"]);
        // Over the budget before a node starts: it does not start.
        let ws = tmp("budget-over");
        let (w, s) = run(PBR, "B1", &ws, LIMITS, vec![spend(600), spend(401)]);
        assert_eq!((s.seen.len(), w.end.clone()), (2, End::Stopped(RunStatus::TokenBudget)));
        assert!(s.seen.iter().all(|(_, _, l)| l.wall <= LIMITS.wall && l.wall > Duration::from_secs(3500)), "the wall left shrinks");
    }

    #[test]
    fn what_is_left_for_a_node_is_the_seats_limits_less_what_was_used() {
        let l = Limits { wall: Duration::from_secs(100), token_budget: 50 };
        assert_eq!(left(&l, Duration::from_secs(30), 20), Ok(Limits { wall: Duration::from_secs(70), token_budget: 30 }));
        assert_eq!(left(&l, Duration::from_secs(30), 50), Ok(Limits { wall: Duration::from_secs(70), token_budget: 0 }));
        assert_eq!(left(&l, Duration::from_secs(30), 51), Err(RunStatus::TokenBudget));
        assert_eq!(left(&l, Duration::from_secs(100), 0), Err(RunStatus::WallClock));
    }

    #[test]
    fn an_edges_keep_puts_back_what_it_does_not_list_and_leaves_target_alone() {
        let ws = tmp("keep");
        write(&ws, "notes.md", "before\n");
        let b1 = Step {
            writes: vec![("PLAN.md", "plan\n"), ("scratch.md", "x\n"), ("notes.md", "changed\n"), ("target/release/x", "bin\n")],
            ..Step::default()
        };
        let (w, s) = run(PBR, "B1", &ws, LIMITS, vec![b1]);
        assert_eq!(w.end, End::Inspect);
        assert_eq!(s.seen.len(), 3);
        assert_eq!(read(&ws, "PLAN.md").as_deref(), Some("plan\n"));
        assert_eq!(read(&ws, "scratch.md"), None);
        assert_eq!(read(&ws, "notes.md").as_deref(), Some("before\n"));
        assert_eq!(read(&ws, "target/release/x").as_deref(), Some("bin\n"));
    }

    #[test]
    fn keep_all_keeps_every_path_and_needs_no_snapshot() {
        let ws = tmp("keep-all");
        let g = graph(PBR);
        assert!(snapshot_for(&g, "B2", &ws).unwrap().is_none(), "B2's one edge keeps all");
        assert!(snapshot_for(&g, "B1", &ws).unwrap().is_some());
        assert!(snapshot_for(&g, "B3", &ws).unwrap().is_some(), "one of B3's edges keeps a list");
        write(&ws, "a.md", "a\n");
        apply_keep(&ws, None, &Keep::All).unwrap();
        assert_eq!(read(&ws, "a.md").as_deref(), Some("a\n"));
        assert!(apply_keep(&ws, None, &Keep::Paths(vec![])).is_err(), "a list needs the workspace as it was");
    }

    #[test]
    fn a_kept_path_is_worked_out_before_it_is_kept() {
        let ws = tmp("keep-normal");
        let before = af_remote::snapshot_but(&ws, &UNKEPT).unwrap();
        write(&ws, "src/main.rs", "main\n");
        write(&ws, "other.md", "o\n");
        apply_keep(&ws, Some(&before), &Keep::Paths(vec!["./src/../src".into()])).unwrap();
        assert_eq!(read(&ws, "src/main.rs").as_deref(), Some("main\n"));
        assert_eq!(read(&ws, "other.md"), None);
    }

    // ---- choosing an edge ---------------------------------------------------------------------

    #[test]
    fn the_first_edge_in_the_files_order_whose_when_holds_and_max_is_left_is_chosen() {
        let g = graph(PBR);
        assert_eq!(choose_edge(&g, "B1", &[0, 0, 0, 0], |_| false), Some(0), "an edge without when holds");
        assert_eq!(choose_edge(&g, "B3", &[0, 0, 0, 0], |_| true), Some(2));
        assert_eq!(choose_edge(&g, "B3", &[0, 0, 0, 0], |_| false), Some(3));
        assert_eq!(choose_edge(&g, "B3", &[0, 0, 1, 0], |_| true), Some(3), "max 1, taken once");
        assert_eq!(choose_edge(&g, "B3", &[], |_| true), Some(2), "no takes yet");
        assert_eq!(choose_edge(&g, "B9", &[0, 0, 0, 0], |_| true), None);
        let bound = graph(&PBR.replace("max = 1", "max = 2"));
        assert_eq!(choose_edge(&bound, "B3", &[0, 0, 1, 0], |_| true), Some(2), "max 2, taken once");
        assert_eq!(choose_edge(&bound, "B3", &[0, 0, 2, 0], |_| true), Some(3));
        let none = graph(&PBR.replace(r#"to = "inspect", keep = "all" }"#, r#"to = "inspect", keep = "all", when = { tool_calls = 0 } }"#));
        assert_eq!(choose_edge(&none, "B3", &[0, 0, 1, 0], |_| false), None);
    }

    #[test]
    fn no_tool_calls_holds_only_after_a_session_with_none() {
        let ws = tmp("tools");
        assert!(holds(&When::NoToolCalls, &ws, 0));
        assert!(!holds(&When::NoToolCalls, &ws, 1));
    }

    #[test]
    fn exists_reads_the_workspace_and_a_link_is_not_there() {
        let ws = tmp("exists");
        let is = |file: &str, exists| holds(&When::Exists { file: file.into(), exists }, &ws, 1);
        assert!(is("PLAN.md", false) && !is("PLAN.md", true));
        write(&ws, "PLAN.md", "p\n");
        write(&ws, "dir/x", "x\n");
        assert!(is("PLAN.md", true) && !is("PLAN.md", false));
        assert!(is("dir", true), "a directory is there");
        std::os::unix::fs::symlink(ws.join("PLAN.md"), ws.join("LINK.md")).unwrap();
        std::os::unix::fs::symlink(ws.join("dir"), ws.join("via")).unwrap();
        assert!(is("LINK.md", false) && is("via/x", false));
        assert!(is("../PLAN.md", false), "outside the workspace is never there");
    }

    #[test]
    fn first_line_compares_the_trimmed_first_line_of_a_regular_file() {
        let ws = tmp("first-line");
        let says = |file: &str, line: &str| holds(&When::FirstLine { file: file.into(), line: line.into() }, &ws, 1);
        assert!(!says("R.md", ""), "a missing file holds no line");
        write(&ws, "R.md", "\t verdict: changes \r\nverdict: ok\n");
        assert!(says("R.md", "verdict: changes"));
        assert!(!says("R.md", "verdict: ok"), "only the first line");
        write(&ws, "E.md", "");
        assert!(says("E.md", ""), "an empty file's first line is empty");
        write(&ws, "N.md", "no newline");
        assert!(says("N.md", "no newline"));
        fs::create_dir_all(ws.join("D.md")).unwrap();
        assert!(!says("D.md", ""), "a directory has no line");
        std::os::unix::fs::symlink(ws.join("R.md"), ws.join("L.md")).unwrap();
        assert!(!says("L.md", "verdict: changes"), "a link is not read");
        write(&ws, "big.md", &format!("{}\n", "x".repeat(70_000)));
        assert!(says("big.md", &"x".repeat(65_536)), "a first line is read up to its cap");
    }

    // ---- a rework's workspace -----------------------------------------------------------------

    #[test]
    fn a_rework_copies_only_the_kept_paths_that_are_there() {
        let (from, to) = (tmp("rework-from"), tmp("rework-to"));
        write(&from, "PLAN.md", "plan\n");
        write(&from, "tests/a.rs", "a\n");
        write(&from, "tests/deep/b.rs", "b\n");
        write(&from, "NOTES.md", "notes\n");
        std::os::unix::fs::symlink(from.join("NOTES.md"), from.join("tests/link.md")).unwrap();
        let n = copy_kept(&from, &to, &["PLAN.md".into(), "./tests".into(), "MISSING.md".into(), "../x".into()]).unwrap();
        assert_eq!(n, 3);
        assert_eq!(read(&to, "PLAN.md").as_deref(), Some("plan\n"));
        assert_eq!(read(&to, "tests/deep/b.rs").as_deref(), Some("b\n"));
        assert_eq!(read(&to, "NOTES.md"), None);
        assert!(fs::symlink_metadata(to.join("tests/link.md")).is_err(), "a link is not copied");
        assert_eq!(copy_kept(&from, &tmp("rework-none"), &[]).unwrap(), 0);
    }

    // ---- the record ---------------------------------------------------------------------------

    fn pi_stream(input: u64, output: u64, tools: usize) -> String {
        let mut s = String::from("{\"type\":\"turn_start\"}\n");
        for i in 0..tools {
            s.push_str(&format!("{{\"type\":\"tool_execution_start\",\"toolCallId\":\"t{i}\",\"toolName\":\"bash\",\"args\":{{\"command\":\"ls\"}}}}\n"));
        }
        s.push_str(&format!(
            "{{\"type\":\"message_end\",\"message\":{{\"role\":\"assistant\",\"content\":[],\"usage\":{{\"input\":{input},\"output\":{output},\"cacheRead\":3,\"cacheWrite\":2}}}}}}\n"
        ));
        s
    }

    fn prices() -> Prices {
        Prices::from_litellm_yaml(
            "model_list:\n  - model_name: coder\n    model_info:\n      input_cost_per_token: 0.5\n      output_cost_per_token: 2\n      cache_read_input_token_cost: 0.1\n      cache_creation_input_token_cost: 1\n",
        )
        .unwrap()
    }

    fn visit(node: &str, edge: Option<&str>) -> Visit {
        let ok = RunResult { status: RunStatus::Finished, counters: Counters::default() };
        Visit { node: node.into(), started_at: 100.0, ended_at: 102.5, result: Ok(ok), edge: edge.map(str::to_string) }
    }

    #[test]
    fn a_nodes_entry_is_measured_from_its_own_stream_and_priced_for_its_model() {
        let g = graph(PBR);
        let e = node_entry(&g.nodes[0], &visit("B1", Some("B2")), &pi_stream(10, 4, 2), Some(&prices()));
        assert_eq!((e["id"].as_str(), e["op"].as_str(), e["harness"].as_str(), e["model"].as_str()), (Some("B1"), Some("plan"), Some("pi"), Some("coder")));
        assert_eq!((e["tokens_input"].as_u64(), e["tokens_output"].as_u64(), e["tokens_cached"].as_u64()), (Some(10), Some(4), Some(3)));
        assert_eq!((e["tokens_cache_write"].as_u64(), e["tokens_reasoning"].as_u64(), e["tool_calls"].as_u64()), (Some(2), Some(0), Some(2)));
        assert_eq!(e["cost_usd"].as_f64(), Some(10.0 * 0.5 + 4.0 * 2.0 + 3.0 * 0.1 + 2.0 * 1.0));
        assert_eq!((e["wall_seconds"].as_f64(), e["edge"].as_str(), e["status"].as_str()), (Some(2.5), Some("B2"), Some("Finished")));
        assert_eq!(e["started_at"].as_str(), Some(utc_rfc3339(100.0).as_str()));
        assert_eq!(e["ended_at"].as_str(), Some(utc_rfc3339(102.5).as_str()));
        let unpriced = node_entry(&g.nodes[1], &visit("B2", None), "", Some(&prices()));
        assert!(unpriced["cost_usd"].is_null() && unpriced["edge"].is_null(), "workhorse is not listed: {unpriced}");
        assert!(node_entry(&g.nodes[0], &visit("B1", None), "", None)["cost_usd"].is_null());
        let mut failed = visit("B1", None);
        failed.result = Err("gone".into());
        assert_eq!(node_entry(&g.nodes[0], &failed, "", None)["status"], "failed: gone");
    }

    #[test]
    fn the_seats_counters_are_the_sums_over_its_nodes_with_the_last_event() {
        let ws = tmp("counters");
        let (w, _) = run(PBR, "B1", &ws, LIMITS, vec![Step { tokens: 5, tool_calls: 2, ..Step::default() }, Step::default(), Step::default()]);
        let c = w.counters();
        assert_eq!((c.tokens, c.tool_calls, c.turns, c.last_event.as_str()), (25, 4, 3, "B3"));
        let mut red = w.clone();
        if let Ok(r) = red.visits[1].result.as_mut() {
            r.counters.red_first = true;
            r.counters.plan_first = true;
            r.counters.test_runs = 2;
            r.counters.failed_builds = 1;
        }
        let c = red.counters();
        assert!(c.red_first && c.plan_first && (c.test_runs, c.failed_builds) == (2, 1));
    }

    #[test]
    fn a_record_writes_reads_back_and_says_whether_the_walk_found_no_route() {
        let dir = tmp("record");
        let r = GraphRecord { name: "b".into(), sha256: "ab".into(), end: NO_ROUTE.into(), nodes: vec![json!({ "id": "B1" })] };
        r.write(&dir).unwrap();
        let back = GraphRecord::read(&dir).unwrap();
        assert_eq!(back, r);
        assert!(back.no_route());
        assert!(!GraphRecord { end: INSPECT.into(), ..r }.no_route());
        assert_eq!(GraphRecord::read(&tmp("no-record")), None);
        assert_eq!([End::Inspect.word(), End::NoRoute.word(), End::Stopped(RunStatus::TokenBudget).word(), End::Failed(String::new()).word()], ["inspect", "no route", "stopped", "failed"]);
    }

    #[test]
    fn each_node_records_its_own_harnesss_version_read_with_its_own_stream() {
        let dir = tmp("versions");
        write(&node_dir(&dir, 0, "B1"), STREAM_FILE, "omp stream");
        write(&node_dir(&dir, 1, "B3"), STREAM_FILE, "codex stream");
        let nodes = vec![json!({ "id": "B1", "harness": "omp" }), json!({ "id": "B3", "harness": "codex" }), json!({ "id": "B2", "harness": "pi" })];
        let r = GraphRecord { name: "b".into(), sha256: "ab".into(), end: INSPECT.into(), nodes }
            .with_versions(&dir, |harness, stream| format!("{harness} read from <{stream}>"));
        let versions: Vec<&str> = r.nodes.iter().map(|n| n["harness_version"].as_str().unwrap_or("none")).collect();
        assert_eq!(versions, ["omp read from <omp stream>", "codex read from <codex stream>", "pi read from <>"], "the third node left no stream");
        let mut row = json!({ "harness_version": "omp/1" });
        r.row_fields(&mut row);
        assert_eq!(row["nodes"][1]["harness_version"], "codex read from <codex stream>");
        assert_eq!(row["harness_version"], "omp/1", "the row's own stays its record_as node's");
    }

    #[test]
    fn a_rows_measures_are_the_sums_over_its_nodes() {
        let node = |tokens: u64, cost: Option<f64>, model: Option<f64>| {
            let mut n = json!({ "cost_usd": cost, "model_seconds": model });
            for k in SUMMED {
                n[k] = json!(tokens);
            }
            n
        };
        let r = GraphRecord { name: "b".into(), sha256: "ab".into(), end: INSPECT.into(), nodes: vec![node(1, Some(0.25), None), node(2, Some(0.5), Some(3.0))] };
        let mut row = json!({ "cost_usd": 9.0, "tokens_input": 99 });
        r.row_fields(&mut row);
        assert_eq!(row["graph"], json!({ "name": "b", "sha256": "ab" }));
        assert_eq!(row["nodes"].as_array().map(Vec::len), Some(2));
        for k in SUMMED {
            assert_eq!(row[k], 3, "{k}");
        }
        assert_eq!((row["cost_usd"].as_f64(), row["model_seconds"].as_f64()), (Some(0.75), Some(3.0)));
        let unpriced = GraphRecord { nodes: vec![node(1, Some(0.25), None), node(1, None, None)], ..r };
        let mut row = json!({});
        unpriced.row_fields(&mut row);
        assert!(row["cost_usd"].is_null() && row["model_seconds"].is_null(), "{row}");
    }

    #[test]
    fn a_record_of_a_walk_reads_each_nodes_own_stream_and_the_seat_gathers_them() {
        let (run_dir, ws) = (tmp("of-run"), tmp("of-ws"));
        let line = LineGraph { name: "b".into(), sha256: "cd".into(), graph: graph(PBR) };
        let (w, _) = run(PBR, "B1", &ws, LIMITS, vec![]);
        for (k, v) in w.visits.iter().enumerate() {
            write(&node_dir(&run_dir, k, &v.node), STREAM_FILE, &pi_stream(10 * (k as u64 + 1), 1, k));
            write(&node_dir(&run_dir, k, &v.node), STDERR_FILE, &format!("err {k}\n"));
        }
        assert!(node_dir(&run_dir, 1, "B2").ends_with("nodes/2-B2"));
        let r = GraphRecord::of(&line, &w, &run_dir, None);
        assert_eq!((r.name.as_str(), r.sha256.as_str(), r.end.as_str()), ("b", "cd", INSPECT));
        let inputs: Vec<u64> = r.nodes.iter().map(|n| n["tokens_input"].as_u64().unwrap()).collect();
        assert_eq!(inputs, [10, 20, 30]);
        gather(&run_dir, &w).unwrap();
        let stream = read(&run_dir, STREAM_FILE).unwrap();
        assert_eq!(stream.matches("message_end").count(), 3);
        assert_eq!(read(&run_dir, STDERR_FILE).as_deref(), Some("err 0\nerr 1\nerr 2\n"));
    }

    // ---- loading and checking -----------------------------------------------------------------

    fn prompts(root: &Path) {
        for rel in ["harness/pi.md", "model/coder.md", "model/workhorse.md", "model/glm-5.4.md"] {
            write(root, rel, "x\n");
        }
        for op in ["plan", "build", "review"] {
            write(root, &format!("recipe/{op}.md"), "x\n");
            write(root, &format!("user/pi-{op}.md"), "x\n");
        }
    }

    #[test]
    fn a_line_graph_is_read_from_the_first_config_that_holds_it_with_its_files_hash() {
        let (a, b, p) = (tmp("cfg-a"), tmp("cfg-b"), tmp("prompts"));
        prompts(&p);
        write(&b, "graphs/b.toml", PBR);
        let classes = Classes::default();
        let line = LineGraph::load(&[a.clone(), b.clone()], &[p.clone()], "rig-b", "b", &classes).unwrap();
        assert_eq!((line.name.as_str(), line.sha256.clone()), ("b", sha256_hex(PBR.as_bytes())));
        let mut resolved = graph(PBR);
        resolved.resolve(&classes).unwrap();
        assert_eq!(line.graph, resolved);
        assert_eq!(line.graph.nodes[0].image, "af-puzzle:stage0", "each node has its class's image");
        write(&a, "graphs/b.toml", &format!("{PBR}# first\n"));
        let first = LineGraph::load(&[a.clone(), b.clone()], &[p.clone()], "rig-b", "b", &classes).unwrap();
        assert_ne!(first.sha256, line.sha256, "the working directory's comes first");
        let e = LineGraph::load(&[a.clone()], &[p.clone()], "rig-b", "c", &classes).unwrap_err();
        assert!(e.contains("config/graphs/c.toml"), "{e}");
        let e = LineGraph::load(&[b.clone()], &[p.clone()], "rig-c", "b", &classes).unwrap_err();
        assert!(e.contains("node-ids") && e.contains("b.toml"), "{e}");
        write(&a, "graphs/bad.toml", "nodes = 1\n");
        assert!(LineGraph::load(&[a.clone()], &[p.clone()], "rig-b", "bad", &classes).unwrap_err().contains("bad.toml"));
        write(&a, "graphs/ghost.toml", &PBR.replace(r#"harness = "pi", model = "coder""#, r#"class = "pi-ghost""#));
        let e = LineGraph::load(&[a], &[p], "rig-b", "ghost", &classes).unwrap_err();
        assert!(e.contains("ghost.toml") && e.contains("B1") && e.contains("pi-ghost"), "{e}");
    }

    #[test]
    fn a_class_nodes_adapter_is_its_classs_for_its_prompt_and_its_layers() {
        let p = tmp("class-adapter");
        prompts(&p);
        write(&p, "model/lite.md", "LITE\n");
        let classes = Classes::parse("[images]\npi = \"i\"\n\n[classes]\npi-lite = { harness = \"pi\", model = \"workhorse\", adapter = \"lite\" }\n").unwrap();
        let mut g = graph(&PBR.replace(r#"harness = "pi", model = "workhorse""#, r#"class = "pi-lite""#));
        g.resolve(&classes).unwrap();
        let line = LineGraph { name: "b".into(), sha256: "cd".into(), graph: g };
        assert_eq!(record_layers(&[p.clone()], &line, "whole").unwrap().model_adapter, "LITE\n");
        let entry = node_entry(&line.graph.nodes[1], &visit("B2", None), "", None);
        assert_eq!((entry["class"].as_str(), entry["model"].as_str()), (Some("pi-lite"), Some("workhorse")));
    }

    #[test]
    fn a_graph_seat_records_its_record_as_nodes_layers_with_the_whole_recipes_hash() {
        let p = tmp("record-layers");
        prompts(&p);
        write(&p, "user/pi-build.md", "build {day}\n");
        write(&p, "model/workhorse.md", "WORKHORSE\n");
        let line = LineGraph { name: "b".into(), sha256: "cd".into(), graph: graph(PBR) };
        let l = record_layers(&[p.clone()], &line, "whole").unwrap();
        assert_eq!((l.harness.as_str(), l.user_template.as_str()), ("pi", "build {day}\n"), "B2, the first build node");
        assert_eq!(l.hashes.recipe, "whole");
        assert_eq!(l.hashes.user_template, sha256_hex(b"build {day}\n"));
        assert_eq!(l.hashes.harness_adapter, sha256_hex(b"x\n"));
        assert_eq!(l.model_adapter, "WORKHORSE\n");
        fs::remove_file(p.join("recipe/build.md")).unwrap();
        assert!(record_layers(&[p], &line, "whole").unwrap_err().contains("recipe/build.md"));
    }

    #[test]
    fn a_nodes_prompt_is_its_harness_and_ops_user_template_filled() {
        let p = tmp("node-prompt");
        prompts(&p);
        write(&p, "user/pi-review.md", "review {year} {day} {part} <{feedback}>\n");
        let g = graph(PBR);
        assert_eq!(node_prompt(&[p.clone()], &g, "B3", (2026, 5, 2), "Fix it.").unwrap(), "review 2026 5 2 <Fix it.>\n");
        assert!(node_prompt(&[p.clone()], &g, "B9", (2026, 5, 2), "").unwrap_err().contains("B9"));
        fs::remove_file(p.join("user/pi-review.md")).unwrap();
        assert!(node_prompt(&[p], &g, "B3", (2026, 5, 2), "").unwrap_err().contains("user/pi-review.md"));
    }

    #[test]
    fn a_nodes_container_is_the_seats_with_its_own_harness_model_and_name() {
        let g = graph(PBR);
        let seat = RunSpec {
            name: "af-day-05-part-1-i12-rig-b-r1-7".into(),
            image: "af-puzzle:stage0".into(),
            rig: Rig { name: "rig-b".into(), harness: "codex".into(), model: "kimi-k3".into(), provider: "anthropic".into(), effort: Some("high".into()) },
            workspace: "/w".into(),
            puzzle_dir: Some("/p".into()),
            network: "af-rigs".into(),
            proxy_key: "key-rig-b".into(),
            proxy_base_url: "http://litellm:4000".into(),
        };
        let run = NodeRun { visit: 2, node: &g.nodes[1], feedback: String::new(), limits: LIMITS };
        let spec = node_spec(&seat, &run);
        assert_eq!(spec.name, "af-day-05-part-1-i12-rig-b-r1-7-3b2");
        assert_eq!(spec.rig, Rig { name: "rig-b".into(), harness: "pi".into(), model: "workhorse".into(), provider: "litellm".into(), effort: None });
        assert_eq!((spec.image, spec.workspace, spec.puzzle_dir), (seat.image, seat.workspace, seat.puzzle_dir));
        assert_eq!((spec.network, spec.proxy_key, spec.proxy_base_url), (seat.network, seat.proxy_key, seat.proxy_base_url));
    }

    #[test]
    fn check_config_checks_each_graph_rig_and_says_which_passed() {
        let dir = tmp("check");
        prompts(&dir.join("prompts"));
        assert!(check_config(&dir).unwrap_err().contains("rigs.toml"), "no rig config");
        write(&dir, "config/rigs.toml", "{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }, rig-b = { graph = \"b\" }, rig-c = { graph = \"c\" } } }");
        write(&dir, "config/graphs/b.toml", PBR);
        write(&dir, "config/graphs/c.toml", PBR);
        let lines = check_config(&dir).unwrap();
        assert_eq!(lines.len(), 2, "one line for each graph rig: {lines:?}");
        assert_eq!(lines[0].as_deref(), Ok("rig-b: config/graphs/b.toml passes"));
        let e = lines[1].as_ref().unwrap_err();
        assert!(e.starts_with("rig-c: ") && e.contains("node-ids"), "{e}");
        write(&dir, "config/rigs.toml", "{ rigs = {} }");
        assert!(check_config(&dir).is_err());
    }
}
