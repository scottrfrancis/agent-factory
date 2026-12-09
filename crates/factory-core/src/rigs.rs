//! The rig config, `config/rigs.toml`: one table per rig under `rigs`, written as one inline-table
//! value so the file also reads as a single `toml::Value`. That form allows no comments and no
//! final newline, so the file's notes live here.
//!
//! The file names the solver rigs the controller runs on each puzzle part (plan: Rigs). Each rig
//! gets its own proxy key with a budget, `LITELLM_KEY_<NAME>` in `~/.config/agent-factory/env`
//! on dev.local. The validator seat is separate: Claude Code on Sonnet 5.5 (AI-017).
//!
//! A rig may name a `host`, the machine it runs on when that is not dev (line G on BladeRunner14,
//! ADR-0014). The host is kept beside the rigs rather than in [`Rig`], which callers build by
//! hand, and read with [`RigConfig::host`].
//!
//! A rig on BladeRunner14 may also set `units = ["plan", "build"]` (B-71): its seat runs as a plan
//! unit and then a build unit on the laptop. Any other value, or `units` on any other rig, is an
//! error. The units are read with [`RigConfig::units`].
//!
//! A rig may instead set `graph`, the name of a file in `config/graphs/` (B-78, ADR-0020), in place
//! of `harness`, `model` and `provider`: its seat runs the graph's sessions. `graph` beside any of
//! those three, or beside `effort`, `host` or `units`, is an error, and its value is a plain name
//! of lowercase letters, digits and dashes, so it names a file in that directory and no other.
//! Such a rig is one of [`RigConfig::rigs`] with an empty harness, model and provider until the
//! controller reads its graph and fills them from the node it is recorded as; the graph's name is
//! read with [`RigConfig::graph`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::thread::is_rig_name;

/// The host a rig with `units` must name: BladeRunner14, the controller's `remote::HOST`.
pub const UNITS_HOST: &str = "bladerunner";
/// The one value `units` may take (B-71).
pub const UNITS: [&str; 2] = ["plan", "build"];

/// One rig: who runs it and on which model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rig {
    pub name: String,
    pub harness: String,
    pub model: String,
    pub provider: String,
    pub effort: Option<String>,
}

/// Every rig the controller starts, sorted by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RigConfig {
    pub rigs: Vec<Rig>,
    /// The host of each rig that names one, by rig name.
    pub hosts: BTreeMap<String, String>,
    /// The units of each rig that names them, by rig name (B-71).
    pub units: BTreeMap<String, Vec<String>>,
    /// The graph of each rig that names one, by rig name (B-78).
    pub graphs: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    rigs: BTreeMap<String, Table>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graph: Option<String>,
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
}

impl RigConfig {
    /// Parses the TOML, either as a document of `[rigs.<name>]` tables or as one inline-table
    /// value, `{ rigs = { <name> = { ... }, ... } }`, the form `config/rigs.toml` takes so that
    /// it also reads as a single `toml::Value`. Unknown keys, missing or mistyped keys, empty
    /// values (an optional `effort` or `host` included), a rig name outside its pattern, `units`
    /// other than `["plan", "build"]` or on a rig whose host is not [`UNITS_HOST`], and a config
    /// with no rigs are errors.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let bad = |e: toml::de::Error| Error::RigConfig(e.message().to_string());
        let file: File = if text.trim_start().starts_with('{') {
            let value: toml::Value = text.trim().parse().map_err(bad)?;
            value.try_into().map_err(bad)?
        } else {
            toml::from_str(text).map_err(bad)?
        };
        if file.rigs.is_empty() {
            return Err(Error::RigConfig("no rigs".into()));
        }
        let mut hosts = BTreeMap::new();
        let mut units = BTreeMap::new();
        let mut graphs = BTreeMap::new();
        let rigs = file
            .rigs
            .into_iter()
            .map(|(name, t)| {
                if !is_rig_name(&name) {
                    return Err(Error::RigConfig(format!("rig name {name:?} does not match ^[a-z][a-z0-9-]{{0,31}}$")));
                }
                if let Some(graph) = &t.graph {
                    let rig = t.graph_rig(&name, graph)?;
                    graphs.insert(name, graph.clone());
                    return Ok(rig);
                }
                let session = |v: &Option<String>, key: &str| {
                    v.clone().ok_or_else(|| Error::RigConfig(format!("rig {name:?} names neither a graph nor its {key}")))
                };
                let (harness, model, provider) = (session(&t.harness, "harness")?, session(&t.model, "model")?, session(&t.provider, "provider")?);
                let values = [&name, &harness, &model, &provider];
                if values.iter().chain(t.effort.as_ref().iter()).chain(t.host.as_ref().iter()).any(|v| v.trim().is_empty()) {
                    return Err(Error::RigConfig(format!("rig {name:?} has an empty value")));
                }
                if let Some(u) = t.units {
                    if t.host.as_deref() != Some(UNITS_HOST) {
                        return Err(Error::RigConfig(format!("rig {name:?} sets units, which only a rig on host {UNITS_HOST:?} may")));
                    }
                    if u != UNITS {
                        return Err(Error::RigConfig(format!("rig {name:?}: units {u:?} is not {UNITS:?}")));
                    }
                    units.insert(name.clone(), u);
                }
                if let Some(host) = t.host {
                    hosts.insert(name.clone(), host);
                }
                Ok(Rig { name, harness, model, provider, effort: t.effort })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { rigs, hosts, units, graphs })
    }

    /// The graph `rig` runs, a file in `config/graphs/` (B-78); `None` for a one-session rig.
    pub fn graph(&self, rig: &str) -> Option<&str> {
        self.graphs.get(rig).map(String::as_str)
    }

    /// The host `rig` runs on, when the config names one; `None` for a rig on dev.
    pub fn host(&self, rig: &str) -> Option<&str> {
        self.hosts.get(rig).map(String::as_str)
    }

    /// The units `rig` runs as, when the config names them (B-71); `None` for a one-unit rig.
    pub fn units(&self, rig: &str) -> Option<&[String]> {
        self.units.get(rig).map(Vec::as_slice)
    }

    /// Renders the config as TOML that [`RigConfig::parse`] reads back.
    pub fn render(&self) -> String {
        let rigs = self
            .rigs
            .iter()
            .map(|r| {
                let graph = self.graphs.get(&r.name).cloned();
                let session = |v: &String| graph.is_none().then(|| v.clone());
                let t = Table {
                    harness: session(&r.harness),
                    model: session(&r.model),
                    provider: session(&r.provider),
                    graph,
                    effort: r.effort.clone(),
                    host: self.hosts.get(&r.name).cloned(),
                    units: self.units.get(&r.name).cloned(),
                };
                (r.name.clone(), t)
            })
            .collect();
        toml::to_string(&File { rigs }).expect("a map of string tables always serializes")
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
        let beside: Vec<&str> = [
            ("harness", self.harness.is_some()),
            ("model", self.model.is_some()),
            ("provider", self.provider.is_some()),
            ("effort", self.effort.is_some()),
            ("host", self.host.is_some()),
            ("units", self.units.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, set)| set.then_some(k))
        .collect();
        if !beside.is_empty() {
            return Err(Error::RigConfig(format!(
                "rig {name:?} sets graph beside {}: a graph names its sessions, on dev",
                beside.join(", ")
            )));
        }
        if !is_graph_name(graph) {
            return Err(Error::RigConfig(format!("rig {name:?}: graph {graph:?} is not a name of lowercase letters, digits and dashes")));
        }
        Ok(Rig { name: name.to_string(), harness: String::new(), model: String::new(), provider: String::new(), effort: None })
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

    #[test]
    fn a_rig_without_a_graph_names_the_session_key_it_lacks() {
        let e = RigConfig::parse("{ rigs = { rig-b = { harness = \"pi\", provider = \"p\" } } }").unwrap_err().to_string();
        assert!(e.contains("model"), "{e}");
        let e = RigConfig::parse("{ rigs = { rig-b = { model = \"m\", provider = \"p\" } } }").unwrap_err().to_string();
        assert!(e.contains("harness"), "{e}");
    }
}
