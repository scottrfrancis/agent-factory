//! A line's graph, `config/graphs/<name>.toml` (docs/plan.md#lines-as-graphs, ADR-0020).
//!
//! A graph lists its nodes, each a session with an op, a rig class (or a harness and a model in
//! place of one, an unnamed class) and a provider, and its edges, each saying which paths cross
//! it (`keep`), when it holds (`when`), how often it may be taken in one run (`max`) and what the
//! next node is told (`feedback`). `inspect` is the one built-in node: the controller checks the
//! seat there, and the seat's run ends.
//!
//! [`Graph::parse`] reads the file's format and refuses what no part of the controller knows, such
//! as a new kind of `when`. [`Graph::check`] then applies the plan's seven rules for the line that
//! names the graph, and names the rule a graph breaks ([`Rule`]). The controller runs only a graph
//! that passes both, so the walk over it always ends: every cycle holds an edge with a `max`.
//!
//! A node that names a class (B-88, ADR-0022) has an empty harness and model until
//! [`Graph::resolve`] gives each node its class's harness, model, adapter and image, as a rig of
//! the class is an instance of it (Type Object, [`crate::classes`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::classes::Classes;
use crate::error::Error;

/// The built-in node that checks the seat: an edge may lead to it, and none leaves it.
pub const INSPECT: &str = "inspect";

/// The op whose node a row is recorded as when the graph names no `record_as`.
pub const BUILD_OP: &str = "build";

/// A line's graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// The sessions, in the file's order; the first starts the seat.
    pub nodes: Vec<Node>,
    /// The edges, in the file's order, which is the order they are tried in.
    pub edges: Vec<Edge>,
    /// The node a rework run starts at; the first node when absent.
    pub rework_from: Option<String>,
    /// The paths a rework run keeps from the seat's last run.
    pub rework_keep: Vec<String>,
    /// The node whose harness and model the seat's row records; see [`Graph::record_as`].
    pub record_as: Option<String>,
}

/// One session of a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Its position: the line's letter and a number, such as `B1`.
    pub id: String,
    /// The recipe part it runs, `prompts/recipe/<op>.md`, and its user prompt's suffix.
    pub op: String,
    /// The rig class it names, or `""` for a node naming a harness and a model (B-88).
    pub class: String,
    pub harness: String,
    pub model: String,
    pub provider: String,
    /// Its class's model adapter and image, once [`Graph::resolve`] has run; empty before.
    pub adapter: String,
    pub image: String,
}

/// One edge of a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    /// A node's id, or [`INSPECT`].
    pub to: String,
    pub keep: Keep,
    /// `None` always holds.
    pub when: Option<When>,
    /// The times the edge may be taken in one run; `None` has no bound.
    pub max: Option<u32>,
    /// The next node's `{feedback}`.
    pub feedback: Option<String>,
}

/// What crosses an edge: every path as the node left it, or only the listed paths, with every
/// other path put back as it was before the node ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    All,
    Paths(Vec<String>),
}

/// When an edge holds, read on the workspace as the node left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// The first line of `file`, trimmed, equals `line`.
    FirstLine { file: String, line: String },
    /// `file` is in the workspace, or is not.
    Exists { file: String, exists: bool },
    /// The node's session sent no tool call (`tool_calls = 0`).
    NoToolCalls,
}

/// The rules [`Graph::check`] applies, one for each of the plan's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Two nodes share an id, or an id is not the line's letter and a number.
    NodeIds,
    /// A node's adapters, recipe part or user prompt is missing.
    Prompts,
    /// A node can't be reached from the first node, or can't reach `inspect`.
    Reach,
    /// A cycle has no edge with a `max`.
    BoundedLoops,
    /// Every edge out of a node has a `when`, so none is sure to hold.
    SureEdge,
    /// A `keep` path is absolute or leaves the workspace.
    KeepPaths,
    /// An edge, `rework_from` or `record_as` names a node that doesn't exist.
    KnownNodes,
}

impl Rule {
    /// The rule's name, as the check's errors and `controller check-graphs` print it.
    pub fn name(self) -> &'static str {
        match self {
            Rule::NodeIds => "node-ids",
            Rule::Prompts => "prompts",
            Rule::Reach => "reach",
            Rule::BoundedLoops => "bounded-loops",
            Rule::SureEdge => "sure-edge",
            Rule::KeepPaths => "keep-paths",
            Rule::KnownNodes => "known-nodes",
        }
    }
}

/// A graph that breaks `rule`, with what broke it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphError {
    pub rule: Rule,
    pub detail: String,
}

impl GraphError {
    fn new(rule: Rule, detail: impl Into<String>) -> Self {
        GraphError { rule, detail: detail.into() }
    }
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.rule.name(), self.detail)
    }
}

impl std::error::Error for GraphError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGraph {
    nodes: Vec<RawNode>,
    #[serde(default)]
    edges: Vec<RawEdge>,
    rework_from: Option<String>,
    #[serde(default)]
    rework_keep: Vec<String>,
    record_as: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNode {
    id: String,
    op: String,
    class: Option<String>,
    harness: Option<String>,
    model: Option<String>,
    provider: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEdge {
    from: String,
    to: String,
    keep: RawKeep,
    when: Option<RawWhen>,
    max: Option<u32>,
    feedback: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawKeep {
    Word(String),
    Paths(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWhen {
    file: Option<String>,
    first_line: Option<String>,
    exists: Option<bool>,
    tool_calls: Option<u64>,
}

fn bad(why: impl Into<String>) -> Error {
    Error::Graph(why.into())
}

/// Whether `s` names a harness, a model, a provider or an op: lowercase letters, digits, `.`,
/// `_` and `-`, starting with a letter or a digit, so it is safe in a prompt file's path.
pub fn is_part_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
        && !s.contains("..")
}

/// `path` as a path inside the workspace, with `.` and `..` worked out: `None` when it is empty,
/// absolute, or leaves the workspace at any point.
pub fn workspace_path(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in Path::new(path).components() {
        match c {
            Component::Normal(name) => out.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

impl RawKeep {
    fn into_keep(self) -> Result<Keep, Error> {
        match self {
            RawKeep::Word(w) if w == "all" => Ok(Keep::All),
            RawKeep::Word(w) => Err(bad(format!("keep {w:?} is neither \"all\" nor a list of paths"))),
            RawKeep::Paths(p) => Ok(Keep::Paths(p)),
        }
    }
}

impl RawWhen {
    /// The one kind of condition the fields make, or an error for any other set of fields.
    fn into_when(self) -> Result<When, Error> {
        let when = match self {
            RawWhen { file: Some(file), first_line: Some(line), exists: None, tool_calls: None } => When::FirstLine { file, line },
            RawWhen { file: Some(file), first_line: None, exists: Some(exists), tool_calls: None } => When::Exists { file, exists },
            RawWhen { file: None, first_line: None, exists: None, tool_calls: Some(0) } => When::NoToolCalls,
            RawWhen { tool_calls: Some(n), .. } if n != 0 => {
                return Err(bad(format!("when tool_calls = {n}: only tool_calls = 0 is a condition the controller knows")));
            }
            _ => {
                return Err(bad(
                    "a when is { file, first_line }, { file, exists } or { tool_calls = 0 }; no other kind is known",
                ));
            }
        };
        if let When::FirstLine { file, .. } | When::Exists { file, .. } = &when
            && workspace_path(file).is_none()
        {
            return Err(bad(format!("when file {file:?} is not a path inside the workspace")));
        }
        Ok(when)
    }
}

impl RawNode {
    /// The node: a class and a provider, or a harness, a model and a provider, each a
    /// [`is_part_name`], as its op is.
    fn into_node(self) -> Result<Node, Error> {
        let id = self.id;
        let given = |v: Option<String>, key: &str| v.ok_or_else(|| bad(format!("node {id:?} names no {key}")));
        let provider = given(self.provider, "provider")?;
        let (class, harness, model) = match self.class {
            Some(class) => {
                if let Some(key) = [("harness", &self.harness), ("model", &self.model)].iter().find_map(|(k, v)| v.as_ref().map(|_| k)) {
                    return Err(bad(format!("node {id:?} names class {class} beside {key}: a class names its harness and model")));
                }
                (class, String::new(), String::new())
            }
            None => (String::new(), given(self.harness, "harness")?, given(self.model, "model")?),
        };
        let session = if class.is_empty() { [("harness", &harness), ("model", &model)] } else { [("class", &class); 2] };
        if let Some((field, v)) = [("op", &self.op), ("provider", &provider)].iter().chain(&session).find(|(_, v)| !is_part_name(v)) {
            return Err(bad(format!("node {id:?}: {field} {v:?} is not a name of lowercase letters, digits, '.', '_' and '-'")));
        }
        Ok(Node { id, op: self.op, class, harness, model, provider, adapter: String::new(), image: String::new() })
    }
}

impl RawEdge {
    fn into_edge(self) -> Result<Edge, Error> {
        if self.max == Some(0) {
            return Err(bad(format!("the edge from {} to {} has max = 0, so it is never taken", self.from, self.to)));
        }
        Ok(Edge {
            keep: self.keep.into_keep()?,
            when: self.when.map(RawWhen::into_when).transpose()?,
            from: self.from,
            to: self.to,
            max: self.max,
            feedback: self.feedback,
        })
    }
}

impl Graph {
    /// Reads a graph file's TOML. A graph needs a node; each node names a class or a harness and
    /// a model, and a provider, each an [`is_part_name`], as its op is; `keep` is `"all"` or a
    /// list; a `when` is one of the three kinds, its file a path inside the workspace; `max` is at
    /// least 1. Unknown keys are errors, so a new part is refused rather than read as something it
    /// is not.
    pub fn parse(text: &str) -> Result<Graph, Error> {
        let raw: RawGraph = toml::from_str(text).map_err(|e| bad(e.message().to_string()))?;
        if raw.nodes.is_empty() {
            return Err(bad("a graph needs a node"));
        }
        Ok(Graph {
            nodes: raw.nodes.into_iter().map(RawNode::into_node).collect::<Result<_, _>>()?,
            edges: raw.edges.into_iter().map(RawEdge::into_edge).collect::<Result<_, _>>()?,
            rework_from: raw.rework_from,
            rework_keep: raw.rework_keep,
            record_as: raw.record_as,
        })
    }

    /// Gives each node its class's harness, model, adapter and image (B-88): a node naming a class,
    /// the class `classes` holds by that name, an error naming the node and the class when it holds
    /// none; a node naming a harness and a model, their unnamed class ([`Classes::unnamed`]).
    pub fn resolve(&mut self, classes: &Classes) -> Result<(), Error> {
        for n in &mut self.nodes {
            let class = match n.class.as_str() {
                "" => classes.unnamed(&n.harness, &n.model).map_err(|e| bad(format!("node {}: {e}", n.id)))?,
                name => classes
                    .get(name)
                    .cloned()
                    .ok_or_else(|| bad(format!("node {} names class {name}, which config/classes.toml does not hold", n.id)))?,
            };
            (n.harness, n.model, n.adapter, n.image) = (class.harness, class.model, class.adapter, class.image);
        }
        Ok(())
    }

    /// The node `id` names, if it is one of the graph's sessions.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The node that starts the seat: the first listed.
    pub fn first(&self) -> &Node {
        &self.nodes[0]
    }

    /// The node a rework run starts at: `rework_from`, else the first node.
    pub fn rework_start(&self) -> &Node {
        self.rework_from.as_deref().and_then(|id| self.node(id)).unwrap_or_else(|| self.first())
    }

    /// The node the seat's row is recorded as: `record_as`, else the first node whose op is
    /// `build`, else the first node.
    pub fn record_as(&self) -> &Node {
        self.record_as
            .as_deref()
            .and_then(|id| self.node(id))
            .or_else(|| self.nodes.iter().find(|n| n.op == BUILD_OP))
            .unwrap_or_else(|| self.first())
    }

    /// The edges out of `id`, with their indices, in the file's order.
    pub fn edges_from<'g>(&'g self, id: &'g str) -> impl Iterator<Item = (usize, &'g Edge)> + 'g {
        self.edges.iter().enumerate().filter(move |(_, e)| e.from == id)
    }

    /// Checks the graph for the line `rig` names, with its prompt files looked for in `prompts`,
    /// the roots in order, and names the first rule it breaks. The rules run in an order where
    /// each can trust the ones before it: ids, then the names edges use, then the paths, the
    /// prompts, reach, loops and sure edges.
    pub fn check(&self, rig: &str, prompts: &[PathBuf]) -> Result<(), GraphError> {
        self.check_ids(rig)?;
        self.check_known()?;
        self.check_keep_paths()?;
        self.check_prompts(prompts)?;
        self.check_reach()?;
        self.check_loops()?;
        self.check_sure_edges()
    }

    fn check_ids(&self, rig: &str) -> Result<(), GraphError> {
        let letter = line_letter(rig);
        let mut seen = BTreeSet::new();
        for n in &self.nodes {
            if !letter.is_some_and(|l| is_position(&n.id, l)) {
                let want = letter.map_or_else(|| format!("{rig} has no line letter"), |l| format!("{l} and a number"));
                return Err(GraphError::new(Rule::NodeIds, format!("node id {:?} is not {rig}'s position: {want}", n.id)));
            }
            if !seen.insert(n.id.as_str()) {
                return Err(GraphError::new(Rule::NodeIds, format!("two nodes are {:?}", n.id)));
            }
        }
        Ok(())
    }

    fn check_known(&self) -> Result<(), GraphError> {
        let unknown = |what: String, id: &str| GraphError::new(Rule::KnownNodes, format!("{what} names {id:?}, which is no node"));
        for e in &self.edges {
            if self.node(&e.from).is_none() {
                return Err(unknown(format!("an edge to {}", e.to), &e.from));
            }
            if e.to != INSPECT && self.node(&e.to).is_none() {
                return Err(unknown(format!("an edge from {}", e.from), &e.to));
            }
        }
        for (field, id) in [("rework_from", &self.rework_from), ("record_as", &self.record_as)] {
            if let Some(id) = id
                && self.node(id).is_none()
            {
                return Err(unknown(field.to_string(), id));
            }
        }
        Ok(())
    }

    fn check_keep_paths(&self) -> Result<(), GraphError> {
        let edges = self.edges.iter().filter_map(|e| match &e.keep {
            Keep::Paths(p) => Some((format!("the edge from {} to {}", e.from, e.to), p)),
            Keep::All => None,
        });
        for (whose, paths) in edges.chain(std::iter::once(("rework_keep".to_string(), &self.rework_keep))) {
            if let Some(p) = paths.iter().find(|p| workspace_path(p).is_none()) {
                return Err(GraphError::new(Rule::KeepPaths, format!("{whose} keeps {p:?}, which is not a path inside the workspace")));
            }
        }
        Ok(())
    }

    fn check_prompts(&self, roots: &[PathBuf]) -> Result<(), GraphError> {
        for n in &self.nodes {
            if let Some(rel) = n.prompt_files().into_iter().find(|rel| !roots.iter().any(|r| r.join(rel).is_file())) {
                return Err(GraphError::new(Rule::Prompts, format!("node {} needs prompts/{rel}, which is missing", n.id)));
            }
        }
        Ok(())
    }

    fn check_reach(&self) -> Result<(), GraphError> {
        let forward = reachable(&self.first().id, |id| self.edges.iter().filter(|e| e.from == id).map(|e| e.to.as_str()).collect());
        if let Some(n) = self.nodes.iter().find(|n| !forward.contains(n.id.as_str())) {
            return Err(GraphError::new(Rule::Reach, format!("node {} can't be reached from {}", n.id, self.first().id)));
        }
        let back = reachable(INSPECT, |id| self.edges.iter().filter(|e| e.to == id).map(|e| e.from.as_str()).collect());
        if let Some(n) = self.nodes.iter().find(|n| !back.contains(n.id.as_str())) {
            return Err(GraphError::new(Rule::Reach, format!("node {} can't reach {INSPECT}", n.id)));
        }
        Ok(())
    }

    fn check_loops(&self) -> Result<(), GraphError> {
        let unbounded: Vec<(&str, &str)> =
            self.edges.iter().filter(|e| e.max.is_none()).map(|e| (e.from.as_str(), e.to.as_str())).collect();
        match find_cycle(&unbounded) {
            Some(at) => Err(GraphError::new(Rule::BoundedLoops, format!("a cycle through {at} has no edge with a max"))),
            None => Ok(()),
        }
    }

    fn check_sure_edges(&self) -> Result<(), GraphError> {
        match self.nodes.iter().find(|n| self.edges_from(&n.id).all(|(_, e)| e.when.is_some())) {
            Some(n) => Err(GraphError::new(Rule::SureEdge, format!("every edge out of {} has a when, so none is sure to hold", n.id))),
            None => Ok(()),
        }
    }
}

impl Node {
    /// The model adapter's name: its class's once resolved, else its model's.
    pub fn adapter(&self) -> &str {
        if self.adapter.is_empty() { &self.model } else { &self.adapter }
    }

    /// The prompt files the node's session needs, relative to a prompts root: its harness and
    /// model adapters, its recipe part and its user prompt. A model's settings file is optional.
    pub fn prompt_files(&self) -> [String; 4] {
        [
            format!("harness/{}.md", self.harness),
            format!("model/{}.md", self.adapter()),
            format!("recipe/{}.md", self.op),
            format!("user/{}-{}.md", self.harness, self.op),
        ]
    }
}

/// The line's letter in upper case: `B` for `rig-b`; `None` for a rig name with no single
/// letter after `rig-`.
pub fn line_letter(rig: &str) -> Option<char> {
    let mut rest = rig.strip_prefix("rig-")?.chars();
    match (rest.next(), rest.next()) {
        (Some(c), None) if c.is_ascii_lowercase() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

/// Whether `id` is a position on line `letter`: the letter and a number from 1, such as `B1`.
pub fn is_position(id: &str, letter: char) -> bool {
    let Some(digits) = id.strip_prefix(letter) else { return false };
    !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Every name reachable from `start` by `next`, `start` included.
fn reachable<'a>(start: &'a str, next: impl Fn(&str) -> Vec<&'a str>) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::from([start]);
    let mut todo = vec![start];
    while let Some(at) = todo.pop() {
        for n in next(at) {
            if seen.insert(n) {
                todo.push(n);
            }
        }
    }
    seen
}

/// A node on a cycle of `edges`, as `(from, to)`, or `None` when they hold no cycle: a
/// depth-first search that meets a node still on its path has closed a cycle.
fn find_cycle<'a>(edges: &[(&'a str, &'a str)]) -> Option<&'a str> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        OnPath,
        Done,
    }
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (from, to) in edges {
        next.entry(from).or_default().push(to);
    }
    let mut marks: BTreeMap<&str, Mark> = BTreeMap::new();
    for &(start, _) in edges {
        if marks.contains_key(start) {
            continue;
        }
        // Each frame is a node and the index of its next edge to follow.
        let mut path = vec![(start, 0usize)];
        marks.insert(start, Mark::OnPath);
        while let Some((at, i)) = path.last_mut() {
            let Some(&to) = next.get(*at).and_then(|v| v.get(*i)) else {
                marks.insert(*at, Mark::Done);
                path.pop();
                continue;
            };
            *i += 1;
            match marks.get(to) {
                Some(Mark::OnPath) => return Some(to),
                Some(Mark::Done) => {}
                None => {
                    marks.insert(to, Mark::OnPath);
                    path.push((to, 0));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder", provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "coder", provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md"] },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;

    fn graph(text: &str) -> Graph {
        Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    /// Checks `g` for the rules that read no prompt files: every rule but [`Rule::Prompts`].
    fn rule_but_prompts(g: &Graph) -> Option<Rule> {
        g.check_ids("rig-b")
            .and_then(|()| g.check_known())
            .and_then(|()| g.check_keep_paths())
            .and_then(|()| g.check_reach())
            .and_then(|()| g.check_loops())
            .and_then(|()| g.check_sure_edges())
            .err()
            .map(|e| e.rule)
    }

    #[test]
    fn a_graph_reads_its_nodes_edges_and_rework_keys_in_order() {
        let g = graph(&format!("{TWO}rework_from = \"B2\"\nrework_keep = [\"PLAN.md\"]\nrecord_as = \"B1\"\n"));
        assert_eq!(g.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["B1", "B2"]);
        assert_eq!(g.edges[0].keep, Keep::Paths(vec!["PLAN.md".into()]));
        assert_eq!(g.edges[1].keep, Keep::All);
        assert_eq!((g.edges[1].to.as_str(), g.edges[1].when.as_ref(), g.edges[1].max), (INSPECT, None, None));
        assert_eq!((g.rework_from.as_deref(), g.rework_keep.as_slice(), g.record_as.as_deref()), (Some("B2"), &["PLAN.md".to_string()][..], Some("B1")));
    }

    #[test]
    fn each_kind_of_when_reads_as_itself() {
        let w = |when: &str| graph(&TWO.replace(r#"keep = "all" }"#, &format!(r#"keep = "all" }}, {{ from = "B2", to = "inspect", keep = "all", when = {when} }}"#))).edges[2].when.clone();
        assert_eq!(w(r#"{ file = "R.md", first_line = "ok" }"#), Some(When::FirstLine { file: "R.md".into(), line: "ok".into() }));
        assert_eq!(w(r#"{ file = "R.md", exists = false }"#), Some(When::Exists { file: "R.md".into(), exists: false }));
        assert_eq!(w(r#"{ tool_calls = 0 }"#), Some(When::NoToolCalls));
    }

    #[test]
    fn a_when_of_another_shape_is_refused() {
        for when in [
            r#"{ file = "R.md" }"#,
            r#"{ first_line = "x" }"#,
            r#"{ file = "R.md", first_line = "x", exists = true }"#,
            r#"{ file = "R.md", tool_calls = 0 }"#,
            r#"{ tool_calls = 1 }"#,
            r#"{ file = "R.md", contains = "x" }"#,
            r#"{ file = "../R.md", exists = true }"#,
            r#"{ file = "/work/R.md", first_line = "x" }"#,
            r#"{}"#,
        ] {
            let text = TWO.replace(r#"keep = ["PLAN.md"] }"#, &format!(r#"keep = ["PLAN.md"], when = {when} }}"#));
            assert!(Graph::parse(&text).is_err(), "{when} is refused");
        }
        let said = |when: &str| {
            let text = TWO.replace(r#"keep = ["PLAN.md"] }"#, &format!(r#"keep = ["PLAN.md"], when = {when} }}"#));
            Graph::parse(&text).unwrap_err().to_string()
        };
        assert!(said(r#"{ tool_calls = 2 }"#).contains("tool_calls = 2"), "a count other than 0 is named");
        assert!(said(r#"{ file = "R.md", tool_calls = 0 }"#).contains("no other kind"), "a mixed shape is not a count");
        assert!(said(r#"{ file = "../R.md", exists = true }"#).contains("inside the workspace"));
    }

    #[test]
    fn keep_is_all_or_a_list_and_max_is_at_least_one() {
        assert!(Graph::parse(&TWO.replace(r#"keep = "all""#, r#"keep = "none""#)).is_err());
        assert!(Graph::parse(&TWO.replace(r#", keep = "all""#, "")).is_err(), "keep is required");
        assert!(Graph::parse(&TWO.replace(r#"keep = "all""#, r#"keep = "all", max = 0"#)).is_err());
        assert_eq!(graph(&TWO.replace(r#"keep = "all""#, r#"keep = "all", max = 2"#)).edges[1].max, Some(2));
    }

    #[test]
    fn a_graph_needs_a_node_and_safe_names_and_no_unknown_key() {
        assert!(Graph::parse("nodes = []\n").is_err());
        assert!(Graph::parse(&TWO.replace(r#"op = "plan""#, r#"op = "../plan""#)).is_err());
        assert!(Graph::parse(&TWO.replace(r#"model = "coder", provider = "litellm" },
  { id = "B2""#, r#"model = "Coder", provider = "litellm" },
  { id = "B2""#)).is_err());
        assert!(Graph::parse(&format!("{TWO}colour = \"red\"\n")).is_err());
        assert!(Graph::parse(&TWO.replace(r#"provider = "litellm" },
  { id = "B2""#, r#"provider = "litellm", host = "x" },
  { id = "B2""#)).is_err());
    }

    #[test]
    fn a_node_names_what_it_lacks_and_a_class_node_has_no_harness_or_model_until_resolved() {
        let e = Graph::parse(&TWO.replace(r#"harness = "pi", model = "coder", provider = "litellm" },
  { id = "B2""#, r#"model = "coder", provider = "litellm" },
  { id = "B2""#)).unwrap_err().to_string();
        assert!(e.contains("B1") && e.contains("harness"), "{e}");
        let e = Graph::parse(&TWO.replace(r#"model = "coder", provider = "litellm" },
  { id = "B2""#, r#"provider = "litellm" },
  { id = "B2""#)).unwrap_err().to_string();
        assert!(e.contains("model"), "{e}");
        let classed = TWO.replace(r#"harness = "pi", model = "coder", provider = "litellm" },
  { id = "B2""#, r#"class = "pi-lite", provider = "litellm" },
  { id = "B2""#);
        let g = graph(&classed);
        assert_eq!((g.nodes[0].class.as_str(), g.nodes[0].harness.as_str(), g.nodes[0].model.as_str()), ("pi-lite", "", ""));
        assert_eq!((g.nodes[1].class.as_str(), g.nodes[1].adapter.as_str(), g.nodes[1].image.as_str()), ("", "", ""));
        assert!(Graph::parse(&classed.replace(r#"op = "plan""#, r#"op = "../plan""#)).is_err(), "a class node's op is a name too");
        assert!(Graph::parse(&classed.replace(r#"provider = "litellm" },
  { id = "B2""#, r#"provider = "Lite" },
  { id = "B2""#)).is_err(), "and its provider");
    }

    #[test]
    fn resolving_gives_each_node_its_class_and_names_a_node_whose_harness_has_no_image() {
        let classes = Classes::parse("[images]\npi = \"img\"\n\n[classes]\npi-lite = { harness = \"pi\", model = \"workhorse\", adapter = \"lite\" }\n").unwrap();
        let mut g = graph(&TWO.replace(r#"id = "B2", op = "build", harness = "pi", model = "coder""#, r#"id = "B2", op = "build", class = "pi-lite""#));
        g.resolve(&classes).unwrap();
        let b2 = &g.nodes[1];
        assert_eq!((b2.harness.as_str(), b2.model.as_str(), b2.adapter.as_str(), b2.image.as_str()), ("pi", "workhorse", "lite", "img"));
        assert_eq!(b2.prompt_files()[1], "model/lite.md", "the class's adapter");
        assert_eq!((g.nodes[0].adapter(), g.nodes[0].image.as_str()), ("coder", "img"));
        let mut omp = graph(&TWO.replace(r#"harness = "pi", model = "coder", provider = "litellm" },
  { id = "B2""#, r#"harness = "omp", model = "coder", provider = "litellm" },
  { id = "B2""#));
        let e = omp.resolve(&classes).unwrap_err().to_string();
        assert!(e.contains("B1") && e.contains("omp"), "{e}");
    }

    #[test]
    fn an_unresolved_nodes_adapter_is_its_model() {
        let n = &graph(TWO).nodes[0];
        assert_eq!(n.adapter(), "coder");
    }

    #[test]
    fn part_names_are_lowercase_and_stay_in_their_directory() {
        for ok in ["pi", "claude-code", "glm-5.4", "qwen3.6-35b-a3b-mtp", "a_b", "9"] {
            assert!(is_part_name(ok), "{ok}");
        }
        for no in ["", "Pi", "-x", ".x", "a..b", "a/b", "a b", &"x".repeat(65)] {
            assert!(!is_part_name(no), "{no}");
        }
        assert!(is_part_name(&"x".repeat(64)));
    }

    #[test]
    fn a_workspace_path_is_relative_and_never_leaves_the_workspace() {
        assert_eq!(workspace_path("PLAN.md"), Some(PathBuf::from("PLAN.md")));
        assert_eq!(workspace_path("./src/../src/main.rs"), Some(PathBuf::from("src/main.rs")));
        assert_eq!(workspace_path("a/b/../../c"), Some(PathBuf::from("c")));
        for no in ["", ".", "/work/PLAN.md", "../PLAN.md", "src/../../TESTS.md", "a/.."] {
            assert_eq!(workspace_path(no), None, "{no:?}");
        }
    }

    #[test]
    fn a_lines_letter_is_the_single_letter_after_rig() {
        assert_eq!(line_letter("rig-b"), Some('B'));
        assert_eq!(line_letter("rig-g"), Some('G'));
        for no in ["rig-", "rig-bb", "rig-1", "line-b", "b", "rig-B"] {
            assert_eq!(line_letter(no), None, "{no}");
        }
    }

    #[test]
    fn a_position_is_the_letter_and_a_number_from_one() {
        assert!(is_position("B1", 'B') && is_position("B12", 'B') && is_position("B10", 'B'));
        for no in ["B", "B0", "B01", "C1", "b1", "B1x", "BB1", "1"] {
            assert!(!is_position(no, 'B'), "{no}");
        }
    }

    #[test]
    fn the_rules_names_are_the_plans() {
        assert_eq!(Rule::KnownNodes.name(), "known-nodes");
        let e = GraphError::new(Rule::SureEdge, "why");
        assert_eq!(e.to_string(), "sure-edge: why");
    }

    #[test]
    fn record_as_is_named_else_the_first_build_else_the_first_node() {
        let g = graph(TWO);
        assert_eq!(g.record_as().id, "B2", "the first build node");
        assert_eq!(graph(&format!("{TWO}record_as = \"B1\"\n")).record_as().id, "B1");
        let no_build = graph(&TWO.replace(r#"op = "build""#, r#"op = "review""#));
        assert_eq!(no_build.record_as().id, "B1");
        let two_builds = graph(&TWO.replace(r#"op = "plan""#, r#"op = "build""#));
        assert_eq!(two_builds.record_as().id, "B1", "the first of two");
    }

    #[test]
    fn a_rework_starts_at_rework_from_else_the_first_node() {
        assert_eq!(graph(TWO).rework_start().id, "B1");
        assert_eq!(graph(&format!("{TWO}rework_from = \"B2\"\n")).rework_start().id, "B2");
    }

    #[test]
    fn the_edges_from_a_node_keep_the_files_order_and_their_indices() {
        let g = graph(&TWO.replace(r#"{ from = "B2", to = "inspect""#, r#"{ from = "B1", to = "inspect", keep = "all" },
  { from = "B2", to = "inspect""#));
        let from: Vec<(usize, &str)> = g.edges_from("B1").map(|(i, e)| (i, e.to.as_str())).collect();
        assert_eq!(from, [(0, "B2"), (1, INSPECT)]);
        assert_eq!(g.edges_from("B9").count(), 0);
    }

    #[test]
    fn a_node_lists_its_four_prompt_files() {
        let n = &graph(TWO).nodes[1];
        assert_eq!(n.prompt_files(), ["harness/pi.md", "model/coder.md", "recipe/build.md", "user/pi-build.md"]);
    }

    fn prompts_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("graph-unit-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for rel in ["harness/pi.md", "model/coder.md", "recipe/plan.md", "recipe/build.md", "user/pi-plan.md", "user/pi-build.md"] {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        d
    }

    #[test]
    fn the_prompts_rule_looks_in_each_root_and_names_the_missing_file() {
        let full = prompts_root("full");
        assert_eq!(graph(TWO).check("rig-b", &[full.clone()]), Ok(()));
        let e = graph(TWO).check("rig-b", &[]).unwrap_err();
        assert_eq!(e.rule, Rule::Prompts);
        assert!(e.detail.contains("prompts/harness/pi.md"), "{e}");
        std::fs::remove_file(full.join("user/pi-build.md")).unwrap();
        let e = graph(TWO).check("rig-b", &[full.clone()]).unwrap_err();
        assert!(e.detail.contains("user/pi-build.md") && e.detail.contains("B2"), "{e}");
        let other = prompts_root("other");
        assert_eq!(graph(TWO).check("rig-b", &[full, other]), Ok(()), "a later root holds it");
        let dir_not_file = prompts_root("dir");
        std::fs::remove_file(dir_not_file.join("model/coder.md")).unwrap();
        std::fs::create_dir_all(dir_not_file.join("model/coder.md")).unwrap();
        assert_eq!(graph(TWO).check("rig-b", &[dir_not_file]).err().map(|e| e.rule), Some(Rule::Prompts), "a directory is not the file");
    }

    #[test]
    fn ids_must_be_the_lines_positions_each_once() {
        assert_eq!(rule_but_prompts(&graph(TWO)), None);
        assert_eq!(graph(TWO).check_ids("rig-c").unwrap_err().rule, Rule::NodeIds);
        assert!(graph(TWO).check_ids("rig-x1").unwrap_err().detail.contains("no line letter"));
        let twice = graph(&TWO.replace(r#"id = "B2""#, r#"id = "B1""#));
        assert!(twice.check_ids("rig-b").unwrap_err().detail.contains("two nodes"));
    }

    #[test]
    fn every_name_an_edge_or_key_uses_must_be_a_node() {
        let known = |text: &str| graph(text).check_known().err().map(|e| e.rule);
        assert_eq!(known(TWO), None);
        assert_eq!(known(&TWO.replace(r#"to = "B2""#, r#"to = "B3""#)), Some(Rule::KnownNodes));
        assert_eq!(known(&TWO.replace(r#"from = "B2""#, r#"from = "inspect""#)), Some(Rule::KnownNodes), "inspect is never left");
        assert_eq!(known(&format!("{TWO}rework_from = \"B3\"\n")), Some(Rule::KnownNodes));
        assert_eq!(known(&format!("{TWO}rework_from = \"inspect\"\n")), Some(Rule::KnownNodes));
        assert_eq!(known(&format!("{TWO}record_as = \"B3\"\n")), Some(Rule::KnownNodes));
        assert_eq!(known(&format!("{TWO}record_as = \"B2\"\nrework_from = \"B1\"\n")), None);
    }

    #[test]
    fn every_keep_path_must_stay_in_the_workspace() {
        let keep = |text: &str| graph(text).check_keep_paths().err().map(|e| e.rule);
        assert_eq!(keep(TWO), None);
        assert_eq!(keep(&TWO.replace(r#"["PLAN.md"]"#, r#"["PLAN.md", "/etc/passwd"]"#)), Some(Rule::KeepPaths));
        assert_eq!(keep(&TWO.replace(r#"["PLAN.md"]"#, r#"["src/../PLAN.md"]"#)), None, "it stays inside");
        assert_eq!(keep(&format!("{TWO}rework_keep = [\"..\"]\n")), Some(Rule::KeepPaths));
        assert_eq!(keep(&format!("{TWO}rework_keep = [\"PLAN.md\"]\n")), None);
    }

    #[test]
    fn every_node_is_reached_from_the_first_and_reaches_inspect() {
        let reach = |text: &str| graph(text).check_reach().err().map(|e| e.rule);
        assert_eq!(reach(TWO), None);
        // B2 loops to itself and never on to inspect.
        assert_eq!(reach(&TWO.replace(r#"to = "inspect""#, r#"to = "B2", max = 1"#)), Some(Rule::Reach));
        // B2 is reached from nothing.
        assert_eq!(reach(&TWO.replace(r#"from = "B1", to = "B2""#, r#"from = "B1", to = "inspect""#)), Some(Rule::Reach));
        // A loop that only points at itself is still out of reach of the first node.
        let island = r#"
nodes = [
  { id = "B1", op = "plan",  harness = "pi", model = "coder", provider = "litellm" },
  { id = "B2", op = "build", harness = "pi", model = "coder", provider = "litellm" },
  { id = "B3", op = "build", harness = "pi", model = "coder", provider = "litellm" },
]
edges = [
  { from = "B1", to = "inspect", keep = "all" },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "B2", keep = "all", max = 1 },
  { from = "B2", to = "inspect", keep = "all" },
]
"#;
        let e = graph(island).check_reach().unwrap_err();
        assert!(e.detail.contains("B2") && e.detail.contains("reached from B1"), "{e}");
        // A conditional or bounded edge still reaches.
        assert_eq!(reach(&TWO.replace(r#"keep = "all" }"#, r#"keep = "all", max = 1, when = { tool_calls = 0 } }"#)), None);
    }

    #[test]
    fn a_cycle_needs_an_edge_with_a_max() {
        let loops = |text: &str| graph(text).check_loops().err().map(|e| e.rule);
        let back = |edge: &str| TWO.replace(r#"keep = "all" }"#, &format!(r#"keep = "all" }}, {edge}"#));
        assert_eq!(loops(TWO), None);
        assert_eq!(loops(&back(r#"{ from = "B2", to = "B1", keep = "all" }"#)), Some(Rule::BoundedLoops));
        assert_eq!(loops(&back(r#"{ from = "B2", to = "B1", keep = "all", max = 1 }"#)), None);
        assert_eq!(loops(&back(r#"{ from = "B2", to = "B2", keep = "all", when = { tool_calls = 0 } }"#)), Some(Rule::BoundedLoops));
        assert_eq!(loops(&back(r#"{ from = "B2", to = "B2", keep = "all", max = 3 }"#)), None);
    }

    #[test]
    fn cycle_detection_finds_long_and_short_cycles_and_passes_a_dag() {
        assert_eq!(find_cycle(&[]), None);
        assert_eq!(find_cycle(&[("a", "b"), ("b", "c"), ("a", "c"), ("c", "inspect")]), None, "a diamond");
        assert_eq!(find_cycle(&[("a", "a")]), Some("a"));
        assert_eq!(find_cycle(&[("a", "b"), ("b", "c"), ("c", "a")]).is_some(), true);
        assert_eq!(find_cycle(&[("x", "y"), ("a", "b"), ("b", "c"), ("c", "b")]).map(|n| n == "b" || n == "c"), Some(true));
        // A node reached twice on separate paths is no cycle.
        assert_eq!(find_cycle(&[("a", "c"), ("b", "c"), ("c", "d"), ("a", "b")]), None);
    }

    #[test]
    fn a_node_needs_an_edge_without_a_when() {
        let sure = |text: &str| graph(text).check_sure_edges().err().map(|e| e.rule);
        assert_eq!(sure(TWO), None);
        let only_when = TWO.replace(r#"keep = "all" }"#, r#"keep = "all", when = { file = "D", exists = true } }"#);
        assert_eq!(sure(&only_when), Some(Rule::SureEdge));
        let with_sure = only_when.replace(r#"exists = true } }"#, r#"exists = true } }, { from = "B2", to = "B1", keep = "all", max = 1 }"#);
        assert_eq!(sure(&with_sure), None, "an edge with a max and no when counts");
    }

    #[test]
    fn the_check_names_the_first_rule_broken_in_its_order() {
        // Unknown names are found before reach, which would also fail.
        let g = graph(&TWO.replace(r#"to = "B2""#, r#"to = "B7""#));
        assert_eq!(rule_but_prompts(&g), Some(Rule::KnownNodes));
        // Ids come first of all.
        assert_eq!(graph(TWO).check("rig-c", &[]).unwrap_err().rule, Rule::NodeIds);
    }
}
