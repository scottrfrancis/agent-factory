//! The rig config, `config/rigs.toml` (docs/plan.md#rigs-in-configuration, ADR-0022): the limits
//! the controller enforces, each line's rig and the rigs in the roles the factory fixes, as
//! standard TOML tables with comments.
//!
//! - `[limits]` gives each limit ([`Limits`]); one it leaves out keeps the value the controller
//!   used before B-88 ([`DEFAULT_LIMITS`]).
//! - `[rigs]` gives each line's rig. A rig names a rig class (`class`, one of
//!   `config/classes.toml`'s) and its `provider`, or a `graph` (B-78, ADR-0020), or a `harness`,
//!   a `model` and a `provider` in place of a class, which makes an unnamed class. It may also
//!   set `key`, the env-file name of its proxy key ([`RigConfig::key`]), and any limit, which
//!   overrides `[limits]` for that rig ([`RigConfig::limits`]).
//! - `[roles]` gives the validator and the explainer ([`ROLE_NAMES`]), each a [`Role`]: its class,
//!   provider and key, and any limit. A role the table leaves out is the controller's own.
//!
//! A class is the type and a rig an instance of it (Type Object, [`crate::classes`]). A rig that
//! names a class has an empty harness and model until [`RigConfig::resolve`] gives it its class's,
//! as a graph rig has until the controller reads its graph. `effort` is refused: a class's
//! settings live in its model adapter's `.toml`. Each rig keeps its proxy key in
//! `~/.config/agent-factory/env` on dev.local.
//!
//! The form before B-88, one inline-table value `{ rigs = { ... } }`, still parses, with `limits`
//! and `roles` beside `rigs`, and so does a document of `[rigs.<name>]` tables.
//!
//! A rig may name a `host`, the machine it runs on when that is not dev (line G on BladeRunner14,
//! ADR-0014). The host is kept beside the rigs rather than in [`Rig`], which callers build by
//! hand, and read with [`RigConfig::host`].
//!
//! A rig on BladeRunner14 may also set `units = ["plan", "build"]` (B-71): its seat runs as a plan
//! unit and then a build unit on the laptop. Any other value, or `units` on any other rig, is an
//! error. The units are read with [`RigConfig::units`].
//!
//! A graph rig's `graph` is the name of a file in `config/graphs/`: its seat runs the graph's
//! sessions. `graph` beside a class, a harness, a model, a provider, `effort`, `host` or `units`
//! is an error, and its value is a plain name of lowercase letters, digits and dashes, so it
//! names a file in that directory and no other. Such a rig is one of [`RigConfig::rigs`] with an
//! empty harness, model and provider until the controller reads its graph and fills them from the
//! node it is recorded as; the graph's name is read with [`RigConfig::graph`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::classes::Classes;
use crate::error::Error;
use crate::graph::is_part_name;
use crate::thread::is_rig_name;

/// The host a rig with `units` must name: BladeRunner14, the controller's `remote::HOST`.
pub const UNITS_HOST: &str = "bladerunner";
/// The one value `units` may take (B-71).
pub const UNITS: [&str; 2] = ["plan", "build"];
/// The one value `runner` may take: the rig's line runs on its own runner (B-84).
pub const LINE_RUNNER: &str = "line";
/// The roles `[roles]` may name.
pub const ROLE_NAMES: [&str; 2] = ["validator", "explainer"];

/// One rig: who runs it and on which model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rig {
    pub name: String,
    pub harness: String,
    pub model: String,
    pub provider: String,
    pub effort: Option<String>,
}

/// The limits the controller enforces on a rig's or a role's runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// A seat's, or a role's run's, wall-clock limit.
    pub wall_seconds: u64,
    /// A run's token budget.
    pub tokens: u64,
    /// The most runs a rig, or the validator, has on one part.
    pub runs: u32,
    /// A solution's time on one input.
    pub solution_seconds: u64,
    pub solution_memory_mb: u64,
    /// The budget a key needs left, in dollars, before a seat on it starts.
    pub min_left_usd: f64,
}

/// The limits before B-88, which a file that sets none keeps.
pub const DEFAULT_LIMITS: Limits =
    Limits { wall_seconds: 2700, tokens: 50_000_000, runs: 3, solution_seconds: 60, solution_memory_mb: 4096, min_left_usd: 0.5 };

/// A rig in one of the roles the factory fixes: its class's name, its provider and the env-file
/// name of its proxy key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub class: String,
    pub provider: String,
    pub key: String,
}

/// Every rig the controller starts, sorted by name, and the roles.
#[derive(Debug, Clone, PartialEq)]
pub struct RigConfig {
    pub rigs: Vec<Rig>,
    /// The host of each rig that names one, by rig name.
    pub hosts: BTreeMap<String, String>,
    /// The units of each rig that names them, by rig name (B-71).
    pub units: BTreeMap<String, Vec<String>>,
    /// The graph of each rig that names one, by rig name (B-78).
    pub graphs: BTreeMap<String, String>,
    /// The class each rig names, by rig name (B-88).
    pub classes: BTreeMap<String, String>,
    /// The proxy key of each rig that names its own, by rig name.
    pub keys: BTreeMap<String, String>,
    /// The runner of each rig whose line runs on its own, by rig name (B-84).
    pub runners: BTreeMap<String, String>,
    /// The roles, by name.
    pub roles: BTreeMap<String, Role>,
    /// `[limits]` as the file sets it.
    limits: LimitSet,
    /// The limits each rig or role sets of its own, by name.
    rig_limits: BTreeMap<String, LimitSet>,
    role_limits: BTreeMap<String, LimitSet>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, skip_serializing_if = "LimitSet::is_empty")]
    limits: LimitSet,
    rigs: BTreeMap<String, Table>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    roles: BTreeMap<String, RoleTable>,
}

/// A rig's table. Its limits are the keys no field takes, read as a [`LimitSet`], which refuses
/// any other key.
#[derive(Default, Serialize, Deserialize)]
struct Table {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graph: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runner: Option<String>,
    #[serde(flatten)]
    rest: toml::Table,
}

/// A role's table, its limits read as a rig's are.
#[derive(Serialize, Deserialize)]
struct RoleTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(flatten)]
    rest: toml::Table,
}

/// The limits one table sets: `[limits]`, or a rig's or a role's own. Each is a positive number.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wall_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    solution_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    solution_memory_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_left_usd: Option<f64>,
}

fn bad(why: String) -> Error {
    Error::RigConfig(why)
}

impl LimitSet {
    /// The limits of `rest`, the keys of `whose` table that no field took.
    fn of(rest: toml::Table, whose: &str) -> Result<LimitSet, Error> {
        let set: LimitSet = toml::Value::Table(rest).try_into().map_err(|e: toml::de::Error| bad(format!("{whose}: {}", e.message())))?;
        set.checked(whose)
    }

    /// The set, or an error naming the first limit that is not a positive number.
    fn checked(self, whose: &str) -> Result<LimitSet, Error> {
        let whole = [
            ("wall_seconds", self.wall_seconds),
            ("tokens", self.tokens),
            ("runs", self.runs.map(u64::from)),
            ("solution_seconds", self.solution_seconds),
            ("solution_memory_mb", self.solution_memory_mb),
        ];
        let zero = whole.iter().find(|(_, v)| *v == Some(0)).map(|(k, _)| format!("{k} = 0"));
        let money = self.min_left_usd.filter(|v| !(v.is_finite() && *v > 0.0)).map(|v| format!("min_left_usd = {v}"));
        match zero.or(money) {
            Some(kv) => Err(bad(format!("{whose}: {kv} is not a positive number"))),
            None => Ok(self),
        }
    }

    /// `base` with each limit this set names in place of its own.
    fn over(&self, base: Limits) -> Limits {
        Limits {
            wall_seconds: self.wall_seconds.unwrap_or(base.wall_seconds),
            tokens: self.tokens.unwrap_or(base.tokens),
            runs: self.runs.unwrap_or(base.runs),
            solution_seconds: self.solution_seconds.unwrap_or(base.solution_seconds),
            solution_memory_mb: self.solution_memory_mb.unwrap_or(base.solution_memory_mb),
            min_left_usd: self.min_left_usd.unwrap_or(base.min_left_usd),
        }
    }

    fn is_empty(&self) -> bool {
        *self == LimitSet::default()
    }

    /// The set as the keys of a rig's or a role's table.
    fn table(&self) -> toml::Table {
        match toml::Value::try_from(self) {
            Ok(toml::Value::Table(t)) => t,
            _ => toml::Table::new(),
        }
    }
}

/// Whether `s` may name a variable of the env file: a capital letter, then capitals, digits and
/// `_`.
fn is_env_name(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// The env-file name of a rig's proxy key when it names none: `LITELLM_KEY_` and its name in
/// capitals, with `-` as `_`.
pub fn default_key(rig: &str) -> String {
    format!("LITELLM_KEY_{}", rig.to_uppercase().replace('-', "_"))
}

impl RigConfig {
    /// Parses the TOML: a document of standard tables, or one inline-table value, the form
    /// `config/rigs.toml` took before B-88. Unknown keys, missing or mistyped keys, empty values,
    /// a rig name outside its pattern, a limit that is not a positive number, `effort`, a role
    /// the factory does not have, `units` other than `["plan", "build"]` or on a rig whose host
    /// is not [`UNITS_HOST`], and a config with no rigs are errors.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let parse_error = |e: toml::de::Error| bad(e.message().to_string());
        let file: File = if text.trim_start().starts_with('{') {
            let value: toml::Value = text.trim().parse().map_err(parse_error)?;
            value.try_into().map_err(parse_error)?
        } else {
            toml::from_str(text).map_err(parse_error)?
        };
        if file.rigs.is_empty() {
            return Err(bad("no rigs".into()));
        }
        let mut c = RigConfig {
            rigs: Vec::new(),
            hosts: BTreeMap::new(),
            units: BTreeMap::new(),
            graphs: BTreeMap::new(),
            classes: BTreeMap::new(),
            keys: BTreeMap::new(),
            runners: BTreeMap::new(),
            roles: BTreeMap::new(),
            limits: file.limits.checked("[limits]")?,
            rig_limits: BTreeMap::new(),
            role_limits: BTreeMap::new(),
        };
        for (name, t) in file.rigs {
            c.add_rig(name, t)?;
        }
        for (name, t) in file.roles {
            c.add_role(name, t)?;
        }
        Ok(c)
    }

    fn add_rig(&mut self, name: String, mut t: Table) -> Result<(), Error> {
        if !is_rig_name(&name) {
            return Err(bad(format!("rig name {name:?} does not match ^[a-z][a-z0-9-]{{0,31}}$")));
        }
        let limits = LimitSet::of(std::mem::take(&mut t.rest), &format!("rig {name:?}"))?;
        if let Some(key) = &t.key {
            if !is_env_name(key) {
                return Err(bad(format!("rig {name:?}: key {key:?} is not the name of a variable of the env file")));
            }
            self.keys.insert(name.clone(), key.clone());
        }
        if let Some(runner) = t.runner.take() {
            if runner != LINE_RUNNER {
                return Err(bad(format!("rig {name:?}: runner {runner:?} is not {LINE_RUNNER:?}")));
            }
            self.runners.insert(name.clone(), runner);
        }
        self.rig_limits.insert(name.clone(), limits);
        let rig = match (&t.graph, &t.class) {
            (Some(graph), _) => {
                let rig = t.graph_rig(&name, graph)?;
                self.graphs.insert(name, graph.clone());
                rig
            }
            (None, Some(class)) => {
                let rig = t.class_rig(&name, class)?;
                self.classes.insert(name.clone(), class.clone());
                self.session(rig, t)?
            }
            (None, None) => {
                let rig = t.inline_rig(&name)?;
                self.session(rig, t)?
            }
        };
        self.rigs.push(rig);
        Ok(())
    }

    /// A one-session rig, a class's or an inline one, with its host and units kept.
    fn session(&mut self, rig: Rig, t: Table) -> Result<Rig, Error> {
        let name = &rig.name;
        if t.effort.is_some() {
            return Err(bad(format!("rig {name:?} sets effort, which its class's model adapter settings replace")));
        }
        if t.host.as_ref().is_some_and(|h| h.trim().is_empty()) {
            return Err(bad(format!("rig {name:?} has an empty value")));
        }
        if let Some(u) = t.units {
            if t.host.as_deref() != Some(UNITS_HOST) {
                return Err(bad(format!("rig {name:?} sets units, which only a rig on host {UNITS_HOST:?} may")));
            }
            if u != UNITS {
                return Err(bad(format!("rig {name:?}: units {u:?} is not {UNITS:?}")));
            }
            self.units.insert(name.clone(), u);
        }
        if let Some(host) = t.host {
            self.hosts.insert(name.clone(), host);
        }
        Ok(rig)
    }

    fn add_role(&mut self, name: String, t: RoleTable) -> Result<(), Error> {
        if !ROLE_NAMES.contains(&name.as_str()) {
            return Err(bad(format!("role {name:?} is not one of {ROLE_NAMES:?}")));
        }
        let need = |v: Option<String>, key: &str| {
            v.filter(|s| !s.trim().is_empty()).ok_or_else(|| bad(format!("role {name:?} names no {key}")))
        };
        let role = Role { class: need(t.class, "class")?, provider: need(t.provider, "provider")?, key: need(t.key, "key")? };
        if !is_part_name(&role.class) || !is_env_name(&role.key) {
            return Err(bad(format!("role {name:?}: class {:?} or key {:?} is not a name", role.class, role.key)));
        }
        self.role_limits.insert(name.clone(), LimitSet::of(t.rest, &format!("role {name:?}"))?);
        self.roles.insert(name, role);
        Ok(())
    }

    /// The graph `rig` runs, a file in `config/graphs/` (B-78); `None` for a one-session rig.
    pub fn graph(&self, rig: &str) -> Option<&str> {
        self.graphs.get(rig).map(String::as_str)
    }

    /// The class `rig` names (B-88); `None` for a rig that names none, inline or a graph.
    pub fn class(&self, rig: &str) -> Option<&str> {
        self.classes.get(rig).map(String::as_str)
    }

    /// The host `rig` runs on, when the config names one; `None` for a rig on dev.
    pub fn host(&self, rig: &str) -> Option<&str> {
        self.hosts.get(rig).map(String::as_str)
    }

    /// The units `rig` runs as, when the config names them (B-71); `None` for a one-unit rig.
    pub fn units(&self, rig: &str) -> Option<&[String]> {
        self.units.get(rig).map(Vec::as_slice)
    }

    /// The runner of `rig`'s line, `Some("line")` when its own runner drains it (B-84); `None`
    /// for a rig the pass runs, or one the config does not hold.
    pub fn runner(&self, rig: &str) -> Option<&str> {
        self.runners.get(rig).map(String::as_str)
    }

    /// The role `name`, when `[roles]` names it.
    pub fn role(&self, name: &str) -> Option<&Role> {
        self.roles.get(name)
    }

    /// The env-file name of the proxy key of the rig or role `name`: its own, else
    /// [`default_key`].
    pub fn key(&self, name: &str) -> String {
        let own = self.keys.get(name).or_else(|| self.roles.get(name).map(|r| &r.key));
        own.cloned().unwrap_or_else(|| default_key(name))
    }

    /// The limits of the rig or role `name`: `[limits]` over [`DEFAULT_LIMITS`], and the ones it
    /// sets of its own over those. A name that is neither gets `[limits]`.
    pub fn limits(&self, name: &str) -> Limits {
        let table = self.limits.over(DEFAULT_LIMITS);
        let own = self.rig_limits.get(name).or_else(|| self.role_limits.get(name));
        own.map_or(table, |l| l.over(table))
    }

    /// Gives each rig that names a class `classes` holds that class's harness and model, and
    /// returns each rig that names one it lacks, with why. Such a rig keeps its empty harness
    /// and model, so it is seated nowhere.
    pub fn resolve(&mut self, classes: &Classes) -> BTreeMap<String, String> {
        let mut refused = BTreeMap::new();
        for r in &mut self.rigs {
            let Some(name) = self.classes.get(&r.name) else { continue };
            match classes.get(name) {
                Some(c) => (r.harness, r.model) = (c.harness.clone(), c.model.clone()),
                None => {
                    refused.insert(r.name.clone(), format!("rig {} names class {name}, which config/classes.toml does not hold", r.name));
                }
            }
        }
        refused
    }

    /// The role `role` as a rig named for it, with its class's harness and model and its own
    /// provider. A role the file does not name, or whose class `classes` lacks, is an error.
    pub fn role_rig(&self, role: &str, classes: &Classes) -> Result<Rig, Error> {
        let r = self.role(role).ok_or_else(|| bad(format!("[roles] names no role {role:?}")))?;
        let c = classes
            .get(&r.class)
            .ok_or_else(|| bad(format!("role {role} names class {}, which config/classes.toml does not hold", r.class)))?;
        Ok(Rig { name: role.into(), harness: c.harness.clone(), model: c.model.clone(), provider: r.provider.clone(), effort: None })
    }

    /// Renders the config as TOML that [`RigConfig::parse`] reads back.
    pub fn render(&self) -> String {
        let rigs = self.rigs.iter().map(|r| (r.name.clone(), self.table(r))).collect();
        let roles = self
            .roles
            .iter()
            .map(|(n, r)| {
                let rest = self.role_limits.get(n).map(LimitSet::table).unwrap_or_default();
                (n.clone(), RoleTable { class: Some(r.class.clone()), provider: Some(r.provider.clone()), key: Some(r.key.clone()), rest })
            })
            .collect();
        toml::to_string(&File { limits: self.limits, rigs, roles }).expect("a map of string tables always serializes")
    }

    /// `r`'s table as [`RigConfig::render`] writes it.
    fn table(&self, r: &Rig) -> Table {
        let graph = self.graphs.get(&r.name).cloned();
        let class = self.classes.get(&r.name).cloned();
        let inline = graph.is_none() && class.is_none();
        let session = |v: &String, on: bool| on.then(|| v.clone());
        Table {
            harness: session(&r.harness, inline),
            model: session(&r.model, inline),
            provider: session(&r.provider, graph.is_none()),
            graph,
            class,
            effort: r.effort.clone(),
            host: self.hosts.get(&r.name).cloned(),
            units: self.units.get(&r.name).cloned(),
            key: self.keys.get(&r.name).cloned(),
            runner: self.runners.get(&r.name).cloned(),
            rest: self.rig_limits.get(&r.name).map(LimitSet::table).unwrap_or_default(),
        }
    }
}

/// Whether `s` may name a graph file: lowercase letters, digits and dashes, so `config/graphs/<s>.toml`
/// is a file in that directory.
pub fn is_graph_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Table {
    /// The [`Rig`] of a rig named `name` that runs `graph`, once nothing beside the graph names
    /// what only a one-session rig may: its harness, model and provider stay empty until the
    /// controller reads the graph.
    fn graph_rig(&self, name: &str, graph: &str) -> Result<Rig, Error> {
        let beside = self.beside(&[
            ("class", self.class.is_some()),
            ("harness", self.harness.is_some()),
            ("model", self.model.is_some()),
            ("provider", self.provider.is_some()),
            ("effort", self.effort.is_some()),
            ("host", self.host.is_some()),
            ("units", self.units.is_some()),
        ]);
        if !beside.is_empty() {
            return Err(bad(format!("rig {name:?} sets graph beside {beside}: a graph names its sessions, on dev")));
        }
        if !is_graph_name(graph) {
            return Err(bad(format!("rig {name:?}: graph {graph:?} is not a name of lowercase letters, digits and dashes")));
        }
        Ok(Rig { name: name.to_string(), harness: String::new(), model: String::new(), provider: String::new(), effort: None })
    }

    /// The [`Rig`] of a rig named `name` that names `class`, with its provider, and its harness and
    /// model empty until [`RigConfig::resolve`].
    fn class_rig(&self, name: &str, class: &str) -> Result<Rig, Error> {
        let beside = self.beside(&[("harness", self.harness.is_some()), ("model", self.model.is_some())]);
        if !beside.is_empty() {
            return Err(bad(format!("rig {name:?} sets class beside {beside}: a class names its harness and model")));
        }
        let provider = self.provider.clone().ok_or_else(|| bad(format!("rig {name:?} names class {class} and no provider")))?;
        if !is_part_name(class) || provider.trim().is_empty() {
            return Err(bad(format!("rig {name:?}: class {class:?} or provider {provider:?} is not a name")));
        }
        Ok(Rig { name: name.to_string(), harness: String::new(), model: String::new(), provider, effort: None })
    }

    /// The [`Rig`] of a rig named `name` that names its harness and model, an unnamed class.
    fn inline_rig(&self, name: &str) -> Result<Rig, Error> {
        let session = |v: &Option<String>, key: &str| {
            v.clone().ok_or_else(|| bad(format!("rig {name:?} names neither a graph, a class nor its {key}")))
        };
        let (harness, model, provider) = (session(&self.harness, "harness")?, session(&self.model, "model")?, session(&self.provider, "provider")?);
        if [&harness, &model, &provider].iter().any(|v| v.trim().is_empty()) {
            return Err(bad(format!("rig {name:?} has an empty value")));
        }
        Ok(Rig { name: name.to_string(), harness, model, provider, effort: None })
    }

    /// The keys of `set` that are set, joined for a message.
    fn beside(&self, set: &[(&str, bool)]) -> String {
        set.iter().filter_map(|(k, on)| on.then_some(*k)).collect::<Vec<_>>().join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_config_is_rejected() {
        assert!(RigConfig::parse("").is_err());
        assert!(RigConfig::parse("[rigs]\n").is_err());
    }

    #[test]
    fn an_empty_value_is_rejected() {
        assert!(RigConfig::parse("[rigs.a]\nharness = \"\"\nmodel = \"m\"\nprovider = \"p\"\n").is_err());
    }

    const DOCUMENT: &str = "[rigs.rig-a]\nharness = \"pi\"\nmodel = \"coder\"\nprovider = \"litellm\"\n";
    const INLINE: &str = "{\n  rigs = {\n    rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },\n  },\n}";

    #[test]
    fn the_config_reads_as_one_inline_table_value_as_well_as_a_document() {
        let doc = RigConfig::parse(DOCUMENT).unwrap();
        assert_eq!(RigConfig::parse(INLINE).unwrap(), doc);
        assert_eq!(RigConfig::parse(&format!("{INLINE}\n")).unwrap(), doc);
        let v: toml::Value = INLINE.parse().unwrap();
        assert_eq!(v["rigs"].as_table().unwrap().keys().collect::<Vec<_>>(), ["rig-a"]);
    }

    #[test]
    fn the_inline_form_keeps_every_rule_of_the_document_form() {
        assert!(RigConfig::parse("{ rigs = {} }").is_err(), "no rigs");
        assert!(RigConfig::parse("{ rigs = { a = { harness = \"\", model = \"m\", provider = \"p\" } } }").is_err());
        assert!(RigConfig::parse("{ rigs = { a = { harness = \"h\", model = \"m\", provider = \"p\", x = \"y\" } } }").is_err());
        assert!(RigConfig::parse("{ rigs = { A = { harness = \"h\", model = \"m\", provider = \"p\" } } }").is_err());
        assert!(RigConfig::parse("{ rigs = { a = { harness = \"h\", model = \"m\", provider = \"p\" } }, other = 1 }").is_err());
        assert!(RigConfig::parse("\"rigs\"").is_err());
    }

    const HOSTED: &str = "{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }, rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"bladerunner\" } } }";

    #[test]
    fn a_rigs_host_is_kept_by_name_and_a_rig_without_one_has_none() {
        let c = RigConfig::parse(HOSTED).unwrap();
        assert_eq!(c.host("rig-g"), Some("bladerunner"));
        assert_eq!(c.host("rig-a"), None);
        assert_eq!(c.host("rig-x"), None);
        assert_eq!(c.rigs.len(), 2, "a rig with a host is still a rig");
    }

    #[test]
    fn the_rendered_config_keeps_each_host_and_adds_none() {
        let c = RigConfig::parse(HOSTED).unwrap();
        let text = c.render();
        assert_eq!(text.matches("host").count(), 1, "{text}");
        assert_eq!(RigConfig::parse(&text).unwrap(), c);
        assert!(!RigConfig::parse(DOCUMENT).unwrap().render().contains("host"));
    }

    const TWO_UNITS: &str = "{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }, rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"bladerunner\", units = [\"plan\", \"build\"] } } }";

    #[test]
    fn a_rigs_units_are_kept_by_name_and_rendered_back() {
        let c = RigConfig::parse(TWO_UNITS).unwrap();
        assert_eq!(c.units("rig-g"), Some(&["plan".to_string(), "build".to_string()][..]));
        assert_eq!(c.units("rig-a"), None, "a one-unit rig");
        let text = c.render();
        assert_eq!(text.matches("units").count(), 1, "{text}");
        assert_eq!(RigConfig::parse(&text).unwrap(), c);
        assert!(!RigConfig::parse(HOSTED).unwrap().render().contains("units"));
    }

    const GRAPHED: &str = "{ rigs = { rig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }, rig-b = { graph = \"b-review\" } } }";

    #[test]
    fn a_graph_rig_is_a_rig_with_no_session_of_its_own_and_its_graph_by_name() {
        let c = RigConfig::parse(GRAPHED).unwrap();
        let b = c.rigs.iter().find(|r| r.name == "rig-b").unwrap();
        assert_eq!((b.harness.as_str(), b.model.as_str(), b.provider.as_str(), b.effort.as_ref()), ("", "", "", None));
        assert_eq!(c.graph("rig-b"), Some("b-review"));
        assert_eq!(c.graph("rig-a"), None);
        assert_eq!(c.graphs.len(), 1);
    }

    #[test]
    fn the_rendered_config_keeps_each_graph_and_no_session_beside_it() {
        let c = RigConfig::parse(GRAPHED).unwrap();
        let text = c.render();
        assert_eq!(text.matches("graph").count(), 1, "{text}");
        assert_eq!(text.matches("harness").count(), 1, "only rig-a's: {text}");
        assert_eq!(RigConfig::parse(&text).unwrap(), c);
        assert!(!RigConfig::parse(DOCUMENT).unwrap().render().contains("graph"));
    }

    #[test]
    fn graph_beside_any_key_of_a_session_or_host_is_refused_and_named() {
        for (extra, key) in [
            ("harness = \"pi\"", "harness"),
            ("model = \"m\"", "model"),
            ("provider = \"p\"", "provider"),
            ("effort = \"high\"", "effort"),
            ("host = \"bladerunner\"", "host"),
        ] {
            let text = format!("{{ rigs = {{ rig-b = {{ graph = \"b\", {extra} }} }} }}");
            let e = RigConfig::parse(&text).unwrap_err().to_string();
            assert!(e.contains("graph") && e.contains(key), "{extra}: {e}");
        }
    }

    #[test]
    fn a_graph_name_is_lowercase_letters_digits_and_dashes() {
        for ok in ["b", "b-review", "c2", "0"] {
            assert!(is_graph_name(ok), "{ok}");
        }
        for no in ["", " ", "B", "b.toml", "../b", "b/c", "b_c"] {
            assert!(!is_graph_name(no), "{no}");
            let text = format!("{{ rigs = {{ rig-b = {{ graph = \"{no}\" }} }} }}");
            assert!(RigConfig::parse(&text).unwrap_err().to_string().contains("graph"), "{no:?}");
        }
    }

    const CLASSED: &str = "[rigs]\nrig-a = { class = \"pi-coder\", provider = \"litellm\" }\n";

    fn refused(text: &str) -> String {
        RigConfig::parse(text).unwrap_err().to_string()
    }

    #[test]
    fn each_limit_must_be_a_positive_number_and_the_error_names_it_and_whose_it_is() {
        for key in ["wall_seconds", "tokens", "runs", "solution_seconds", "solution_memory_mb", "min_left_usd"] {
            let e = refused(&format!("[limits]\n{key} = 0\n\n{CLASSED}"));
            assert!(e.contains(&format!("{key} = 0")) && e.contains("[limits]"), "{e}");
            let e = refused(&CLASSED.replace(" }", &format!(", {key} = 0 }}")));
            assert!(e.contains(key) && e.contains("rig-a"), "{e}");
            assert!(RigConfig::parse(&format!("[limits]\n{key} = 1\n\n{CLASSED}")).is_ok(), "{key} = 1");
        }
        for bad in ["-0.5", "nan", "inf", "0.0"] {
            assert!(refused(&format!("[limits]\nmin_left_usd = {bad}\n\n{CLASSED}")).contains("min_left_usd"), "{bad}");
        }
        assert_eq!(RigConfig::parse(&format!("[limits]\nmin_left_usd = 0.01\n\n{CLASSED}")).unwrap().limits("rig-a").min_left_usd, 0.01);
        let e = refused(&format!("{CLASSED}\n[roles]\nvalidator = {{ class = \"c\", provider = \"p\", key = \"K\", runs = 0 }}\n"));
        assert!(e.contains("runs") && e.contains("validator"), "{e}");
    }

    #[test]
    fn a_key_no_field_takes_is_refused_with_the_rig_that_set_it() {
        let e = refused(&CLASSED.replace(" }", ", colour = \"red\" }"));
        assert!(e.contains("rig-a") && e.contains("colour"), "{e}");
    }

    #[test]
    fn a_proxy_key_is_the_name_of_a_variable_of_the_env_file() {
        for ok in ["K", "LITELLM_KEY_RIG_A", "KEY2"] {
            assert!(is_env_name(ok), "{ok}");
        }
        for no in ["", "k", "2K", "KEY-A", "KEY A", "_K"] {
            assert!(!is_env_name(no), "{no}");
            assert!(refused(&CLASSED.replace(" }", &format!(", key = \"{no}\" }}"))).contains("key"), "{no:?}");
        }
    }

    #[test]
    fn a_roles_key_is_its_key_and_a_rigs_own_comes_before_it() {
        let c = RigConfig::parse(&format!("{CLASSED}\n[roles]\nexplainer = {{ class = \"c\", provider = \"p\", key = \"E2\" }}\n")).unwrap();
        assert_eq!(c.key("explainer"), "E2");
        assert_eq!(c.key("validator"), "LITELLM_KEY_VALIDATOR", "a role the file leaves out");
        assert_eq!(default_key("rig-b2"), "LITELLM_KEY_RIG_B2");
    }

    #[test]
    fn a_role_is_one_the_factory_has_with_a_class_a_provider_and_a_key_that_are_names() {
        let role = |r: &str| refused(&format!("{CLASSED}\n[roles]\n{r}\n"));
        assert!(role("reviewer = { class = \"c\", provider = \"p\", key = \"K\" }").contains("reviewer"));
        assert!(role("validator = { class = \"c\", key = \"K\" }").contains("provider"));
        assert!(role("validator = { class = \" \", provider = \"p\", key = \"K\" }").contains("class"));
        assert!(role("validator = { class = \"../c\", provider = \"p\", key = \"K\" }").contains("validator"));
        assert!(role("validator = { class = \"c\", provider = \"p\", key = \"k\" }").contains("validator"));
    }

    #[test]
    fn a_class_rig_needs_a_class_that_is_a_name_and_a_provider_and_keeps_both() {
        let c = RigConfig::parse(CLASSED).unwrap();
        let a = &c.rigs[0];
        assert_eq!((a.harness.as_str(), a.model.as_str(), a.provider.as_str(), c.class("rig-a")), ("", "", "litellm", Some("pi-coder")));
        assert!(refused(&CLASSED.replace("pi-coder", "../x")).contains("rig-a"));
        assert!(refused(&CLASSED.replace("\"litellm\"", "\" \"")).contains("rig-a"));
        assert!(refused(&CLASSED.replace(" }", ", effort = \"high\" }")).contains("effort"));
        assert!(refused(&CLASSED.replace(" }", ", host = \"\" }")).contains("empty"));
    }

    #[test]
    fn the_rendered_config_names_a_class_and_no_harness_and_keeps_limits_keys_and_roles() {
        let text = format!(
            "[limits]\nruns = 2\n\n[rigs]\nrig-a = {{ class = \"pi-coder\", provider = \"litellm\", key = \"K\", tokens = 9 }}\nrig-b = {{ graph = \"b\", runs = 1 }}\n\n[roles]\nvalidator = {{ class = \"c\", provider = \"p\", key = \"V\", wall_seconds = 5 }}\n"
        );
        let mut c = RigConfig::parse(&text).unwrap();
        let classes = crate::classes::Classes::parse("[images]\npi = \"i\"\n\n[classes]\npi-coder = { harness = \"pi\", model = \"coder\" }\n").unwrap();
        assert!(c.resolve(&classes).is_empty());
        let rendered = c.render();
        assert!(!rendered.contains("harness") && !rendered.contains("model"), "a class rig renders its class: {rendered}");
        let back = RigConfig::parse(&rendered).unwrap();
        assert_eq!((back.limits("rig-a").tokens, back.limits("rig-a").runs, back.limits("rig-b").runs), (9, 2, 1));
        assert_eq!((back.key("rig-a"), back.role("validator").map(|r| r.key.as_str())), ("K".to_string(), Some("V")));
        assert_eq!(back.limits("validator").wall_seconds, 5);
        assert!(!RigConfig::parse(CLASSED).unwrap().render().contains("limits"), "no [limits] when the file sets none");
    }

    #[test]
    fn a_rig_without_a_graph_names_the_session_key_it_lacks() {
        let e = RigConfig::parse("{ rigs = { rig-b = { harness = \"pi\", provider = \"p\" } } }").unwrap_err().to_string();
        assert!(e.contains("model"), "{e}");
        let e = RigConfig::parse("{ rigs = { rig-b = { model = \"m\", provider = \"p\" } } }").unwrap_err().to_string();
        assert!(e.contains("harness"), "{e}");
    }
}
