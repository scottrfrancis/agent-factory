//! Rendering a backlog item (docs/line-backlogs.md 2.2, B-83): everything an item's run needs,
//! read from one commit of the factory checkout, so a line runner reads no issue, no rig config,
//! no graph and no prompt.
//!
//! [`Commit::read`] writes the commit's `config/` and `prompts/` to a temporary directory from
//! `git archive`, through the strict tar reader, and the item is built from there by the readers
//! the pass uses (the rig config, the classes, [`LineGraph::load`], [`Layers`] and the two-unit
//! seat's [`two_units`]), so a rendered node is the seat the pass would run from that commit.
//! The working tree and `HEAD` never matter. The graph is resolved at render time: a graph line's
//! item holds a node for every node of its graph, each a dev node on the line's key, and the
//! graph file's bytes as `graph.toml`. A layer missing at the commit is an error that names it,
//! where the pass falls back to its built-in recipe and template, since an item carries only what
//! its commit holds.
//!
//! The bundle is B-82's (`crates/controller/tests/b82_common/mod.rs`): `puzzle/` with the cleaned
//! `puzzle.md` and the input, and `nodes/<id>/` with `node.json`, `prompt.md`, the node's layers
//! and, for a laptop node, `seat.json` and a two-unit seat's `plan/`. The item's pin names the
//! commit and the hash of every file under `nodes/` but `node.json` and `seat.json`. Everything
//! is rendered in memory, and the controller handle writes the bundle whole
//! ([`Controller::write_bundle`]), so a failure leaves nothing under `items/`.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use factory_core::RigConfig;
use factory_core::classes::Classes;
use factory_core::line::{Controller, Item, Limits, Pin};
use serde_json::json;

use crate::equipment;
use crate::graph_run::LineGraph;
use crate::prompts::{APPEND_FILE, Fallbacks, Layers, Role, Units, seat_channel, sha256_hex};
use crate::puzzle::seat_puzzle_md;
use crate::remote::{
    Harness, PLAN_MEMBER, Placement, PlanFile, PlanUnit, RECIPE_FILES, SeatFile, THINKING_DEFAULT, placement, two_units, unit_layers,
};
use crate::runner::{NETWORK, PROXY_IN_NETWORK};
use crate::tar;

/// What an item needs of its issue. `text` is the puzzle text as intake wrote it, with its
/// `Input:` link line; `mode` is `live`, `backfill`, `dry-run` or `rerun`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueFacts {
    pub number: u64,
    pub year: u16,
    pub day: u8,
    pub part: u8,
    pub mode: String,
    pub text: String,
    pub input: Vec<u8>,
    pub feedback: String,
    pub run: u32,
    pub round: u32,
    pub after: String,
    pub start: String,
}

/// Item `id`, for `facts`, rendered from `commit` (anything `git rev-parse` takes) of the git
/// repository `checkout`, added by `added_by` at `added_at`.
#[derive(Debug, Clone, Copy)]
pub struct RenderRequest<'a> {
    pub checkout: &'a Path,
    pub commit: &'a str,
    pub id: &'a str,
    pub facts: &'a IssueFacts,
    pub added_by: &'a str,
    pub added_at: &'a str,
}

/// Renders item `req.id` of `line`, whose directory's name is the line's letter, into
/// `<line dir>/items/<id>/`, and returns the item. It does not append the item: the caller adds
/// it once its bundle is whole. On any error nothing is left under `items/`.
pub fn render_item(line: &Controller, req: &RenderRequest) -> Result<Item, String> {
    let letter = line_of_dir(line.dir())?;
    Commit::read(req.checkout, req.commit)?.render(letter, req)?.write(line)
}

/// The letter a line's directory is named for.
fn line_of_dir(dir: &Path) -> Result<char, String> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_uppercase() => Ok(c),
        _ => Err(format!("{} is not a line's directory, named for its letter", dir.display())),
    }
}

/// An item rendered in memory: the item, its `bundle` not yet set, and its bundle's files by
/// path.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub item: Item,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Rendered {
    /// Writes the bundle under `line`'s `items/` and returns the item naming it.
    pub fn write(self, line: &Controller) -> Result<Item, String> {
        let bundle = line.write_bundle(&self.item.id, &self.files).map_err(text)?;
        Ok(Item { bundle, ..self.item })
    }
}

/// One commit of the factory checkout, its `config/` and `prompts/` written to a temporary
/// directory that is removed when it drops.
#[derive(Debug)]
pub struct Commit {
    /// The full id.
    pub id: String,
    dir: PathBuf,
}

impl Commit {
    /// Reads `commit` of the git repository `checkout`. A commit the repository does not hold is
    /// an error that names it.
    pub fn read(checkout: &Path, commit: &str) -> Result<Commit, String> {
        let unknown = |e: String| format!("commit {commit} is not one of {}: {e}", checkout.display());
        if commit.starts_with('-') {
            return Err(unknown("it reads as an option".into()));
        }
        let id = git(checkout, &["rev-parse", "--verify", &format!("{commit}^{{commit}}")]).map_err(unknown)?;
        let id = String::from_utf8_lossy(&id).trim().to_string();
        // A tree, unlike a commit, gets no pax header, which the strict reader refuses.
        let archive = git(checkout, &["archive", "--format=tar", &format!("{id}^{{tree}}"), "config", "prompts"])
            .map_err(|e| format!("commit {id}: {e}"))?;
        let entries = tar::read(&archive).map_err(|e| format!("commit {id}: {e}"))?;
        let dir = scratch_dir("commit");
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let read = Commit { id, dir };
        tar::extract(&entries, &read.dir).map_err(|e| read.at(e))?;
        Ok(read)
    }

    fn config(&self) -> PathBuf {
        self.dir.join("config")
    }

    fn prompts(&self) -> PathBuf {
        self.dir.join("prompts")
    }

    /// An error from a reader of the temporary directory, naming the commit's path in place of
    /// the directory's, as `<commit>:config/rigs.toml`.
    fn at(&self, e: impl Display) -> String {
        e.to_string().replace(&format!("{}/", self.dir.display()), &format!("{}:", self.id))
    }

    /// Item `req.id` of line `letter`, rendered in memory from the commit: the line is the rig
    /// `rig-<l>` of the commit's `config/rigs.toml`, with its limits and proxy key.
    pub fn render(&self, letter: char, req: &RenderRequest) -> Result<Rendered, String> {
        if req.id.strip_prefix(letter).and_then(|r| r.strip_prefix('-')).is_none_or(str::is_empty) {
            return Err(format!("item {} is not one of line {letter}'s", req.id));
        }
        let rig = format!("rig-{}", letter.to_ascii_lowercase());
        let path = self.config().join("rigs.toml");
        let text = fs::read_to_string(&path).map_err(|e| self.at(format!("{}: {e}", path.display())))?;
        let mut rigs = RigConfig::parse(&text).map_err(|e| self.at(format!("{}: {e}", path.display())))?;
        let classes = equipment::load_classes(&[self.config()]).map_err(|e| self.at(e))?;
        if let Some(why) = rigs.resolve(&classes).remove(&rig) {
            return Err(format!("{why}, at commit {}", self.id));
        }
        if !rigs.rigs.iter().any(|r| r.name == rig) {
            return Err(format!("config/rigs.toml at commit {} names no {rig}", self.id));
        }
        let f = req.facts;
        let mut bundle = Bundle { files: BTreeMap::new(), ymd: (f.year, f.day, f.part), feedback: f.feedback.trim() };
        bundle.put("puzzle/puzzle.md", seat_puzzle_md(&f.text));
        bundle.files.insert("puzzle/input.txt".into(), f.input.clone());
        let limits = rigs.limits(&rig);
        let limits = Limits { wall_seconds: limits.wall_seconds, tokens: limits.tokens };
        match rigs.graph(&rig) {
            Some(name) => self.graph_nodes(&mut bundle, &rigs, &rig, name, &classes)?,
            None => self.session_node(&mut bundle, &rigs, &rig, &classes, req.id, limits.wall_seconds)?,
        }
        let layers = bundle.files.iter().filter_map(|(path, bytes)| {
            let rel = path.strip_prefix("nodes/")?;
            (!(rel.ends_with("/node.json") || rel.ends_with("/seat.json"))).then(|| (rel.to_string(), sha256_hex(bytes)))
        });
        let item = Item {
            id: req.id.to_string(),
            issue: f.number,
            year: f.year,
            day: f.day,
            part: f.part,
            mode: f.mode.clone(),
            run: f.run,
            round: f.round,
            after: f.after.clone(),
            start: f.start.clone(),
            pin: Pin { commit: self.id.clone(), layers: layers.collect() },
            limits,
            feedback: f.feedback.clone(),
            bundle: PathBuf::new(),
            added_by: req.added_by.to_string(),
            added_at: req.added_at.to_string(),
        };
        Ok(Rendered { item, files: bundle.files })
    }

    /// A graph line's nodes (B-78): every node of its graph, read and checked as the pass reads
    /// it, each a dev node on the line's key with its op's layers, and the graph file's bytes as
    /// `graph.toml`, outside `nodes/`, for the runner to walk the edges from.
    fn graph_nodes(&self, bundle: &mut Bundle, rigs: &RigConfig, rig: &str, name: &str, classes: &Classes) -> Result<(), String> {
        let roots = [self.prompts()];
        let line = LineGraph::load(&[self.config()], &roots, rig, name, classes).map_err(|e| self.at(e))?;
        let key_env = rigs.key(rig);
        for n in &line.graph.nodes {
            let layers = Layers::for_op(&roots, &n.op, &n.harness, n.adapter()).map_err(|e| self.at(e))?;
            let dev = DevNode { id: &n.id, harness: &n.harness, model: &n.model, provider: &n.provider, image: &n.image, key_env: &key_env };
            bundle.dev_node(&dev, &layers);
        }
        let graph = self.config().join(format!("graphs/{name}.toml"));
        bundle.files.insert("graph.toml".into(), fs::read(&graph).map_err(|e| self.at(format!("{}: {e}", graph.display())))?);
        Ok(())
    }

    /// A one-session line's node `<L>1`, on its class: on dev, or on BladeRunner14 for a rig on
    /// that host, as one unit or two. Its recipe's halves and, for one unit, its user template
    /// must be at the commit.
    fn session_node(&self, bundle: &mut Bundle, rigs: &RigConfig, rig: &str, classes: &Classes, id: &str, wall_seconds: u64) -> Result<(), String> {
        let e = equipment::rig(rigs, classes, rig).map_err(|e| format!("{e}, at commit {}", self.id))?;
        let (harness, adapter) = (e.rig.harness.as_str(), e.class.adapter.as_str());
        let two = rigs.units(rig).is_some();
        let mut need = vec!["recipe/plan.md".to_string(), "recipe/build.md".to_string()];
        if !two {
            need.push(format!("user/{harness}.md"));
        }
        if let Some(rel) = need.iter().find(|rel| !self.prompts().join(rel).is_file()) {
            return Err(format!("prompts/{rel} is missing at commit {}", self.id));
        }
        let roots = [self.prompts()];
        let layers = Layers::load(&roots, Role::Solver, harness, adapter, Fallbacks::default());
        let line = id.split('-').next().unwrap_or_default();
        let node = format!("{line}1");
        match placement(rigs.host(rig)) {
            Placement::Dev => {
                let key_env = rigs.key(rig);
                let dev = DevNode { id: &node, harness, model: &e.rig.model, provider: &e.rig.provider, image: &e.class.image, key_env: &key_env };
                bundle.dev_node(&dev, &layers);
                Ok(())
            }
            Placement::Remote => {
                let units = if two { Some(two_units(&roots, harness, adapter).map_err(|e| self.at(e))?) } else { None };
                let run = format!("af-{line}-{id}-{node}").to_lowercase();
                bundle.laptop_node(&node, &run, &e.rig, &layers, units, wall_seconds)
            }
            Placement::Unreachable => Err(format!("{rig}'s host at commit {} is one no runner reaches", self.id)),
        }
    }
}

impl Drop for Commit {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What a node on dev runs: its position, its harness, model and provider, its class's image and
/// the env-file name of the line's proxy key.
struct DevNode<'a> {
    id: &'a str,
    harness: &'a str,
    model: &'a str,
    provider: &'a str,
    image: &'a str,
    key_env: &'a str,
}

/// A bundle being rendered: its files by path, and the puzzle's `(year, day, part)` and
/// `{feedback}` every node's prompt is filled with.
struct Bundle<'a> {
    files: BTreeMap<String, Vec<u8>>,
    ymd: (u16, u8, u8),
    feedback: &'a str,
}

impl Bundle<'_> {
    fn put(&mut self, path: &str, text: impl Into<String>) {
        self.files.insert(path.to_string(), text.into().into_bytes());
    }

    fn prompt(&self, layers: &Layers) -> String {
        let (year, day, part) = self.ymd;
        layers.user_prompt(year, day, part, self.feedback)
    }

    /// A node on dev, as the pass's seat runs it on the Docker runner: `node.json` with the
    /// container's settings and the harness's flags, the filled user prompt, the recipe as
    /// `work/AGENTS.md` and `work/CLAUDE.md`, and for Claude Code the adapters it appends.
    fn dev_node(&mut self, n: &DevNode, layers: &Layers) {
        let (flags, appended) = seat_channel(layers);
        let spec = json!({
            "placement": "dev", "harness": n.harness, "model": n.model, "provider": n.provider, "image": n.image,
            "network": NETWORK, "proxy_base_url": PROXY_IN_NETWORK, "key_env": n.key_env, "flags": flags,
        });
        let at = format!("nodes/{}", n.id);
        self.put(&format!("{at}/node.json"), format!("{spec:#}\n"));
        self.put(&format!("{at}/prompt.md"), self.prompt(layers));
        for f in RECIPE_FILES {
            self.put(&format!("{at}/work/{f}"), layers.recipe.clone());
        }
        if let Some(text) = appended {
            self.put(&format!("{at}/layers/{APPEND_FILE}"), text);
        }
    }

    /// A node on BladeRunner14, as the remote runner sends the seat: `node.json` with its harness,
    /// model and provider, `seat.json` with the run's name `run`, the model's settings and the
    /// item's wall limit, the build unit's prompt, and each unit's layers; a one-unit seat keeps
    /// its recipe in `work/`, as its workspace does.
    fn laptop_node(&mut self, node: &str, run: &str, rig: &factory_core::Rig, layers: &Layers, units: Option<(Units, PlanFile)>, wall_seconds: u64) -> Result<(), String> {
        let harness = Harness::parse(&rig.harness).ok_or_else(|| format!("{} runs {}, which BladeRunner14 does not", rig.name, rig.harness))?;
        let (layers, plan) = match units {
            Some((u, settings)) => (u.build_layers(layers), Some(PlanUnit::new(u, settings, self.ymd, self.feedback))),
            None => (layers.clone(), None),
        };
        let seat = SeatFile {
            run: run.to_string(),
            model: rig.model.clone(),
            thinking: layers.thinking().unwrap_or_else(|| THINKING_DEFAULT.into()),
            wall_seconds: wall_seconds.max(1),
            harness,
            server: layers.server.clone(),
            omp: layers.omp.clone(),
            plan: plan.as_ref().map(|p| p.settings.clone()),
        };
        let at = format!("nodes/{node}");
        let spec = json!({ "placement": "laptop", "harness": rig.harness, "model": rig.model, "provider": rig.provider });
        self.put(&format!("{at}/node.json"), format!("{spec:#}\n"));
        self.put(&format!("{at}/seat.json"), seat.render()?);
        self.put(&format!("{at}/prompt.md"), self.prompt(&layers));
        let appended = layers.appended();
        for (f, text) in unit_layers(appended.as_deref(), plan.as_ref().map(|p| p.build_recipe.as_str())) {
            self.put(&format!("{at}/layers/{f}"), text);
        }
        match &plan {
            Some(p) => {
                self.put(&format!("{at}/{PLAN_MEMBER}/prompt.md"), p.prompt.clone());
                for (f, text) in unit_layers(appended.as_deref(), Some(&p.plan_recipe)) {
                    self.put(&format!("{at}/{PLAN_MEMBER}/layers/{f}"), text);
                }
            }
            None => {
                for f in RECIPE_FILES {
                    self.put(&format!("{at}/work/{f}"), layers.recipe.clone());
                }
            }
        }
        Ok(())
    }
}

/// A fresh path under the system's temporary directory for `what`, which nothing else names: the
/// caller makes it and removes it.
pub(crate) fn scratch_dir(what: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    std::env::temp_dir().join(format!("af-{what}-{}-{n}-{nanos}", std::process::id()))
}

/// Runs git in `dir` and returns what it printed, or an error with what it said.
fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {} exited {}: {}", args.first().unwrap_or(&""), out.status, said.trim()));
    }
    Ok(out.stdout)
}

fn text(e: impl Display) -> String {
    e.to_string()
}
