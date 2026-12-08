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
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    rigs: BTreeMap<String, Table>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    harness: String,
    model: String,
    provider: String,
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
        let rigs = file
            .rigs
            .into_iter()
            .map(|(name, t)| {
                if !is_rig_name(&name) {
                    return Err(Error::RigConfig(format!("rig name {name:?} does not match ^[a-z][a-z0-9-]{{0,31}}$")));
                }
                let values = [&name, &t.harness, &t.model, &t.provider];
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
                Ok(Rig { name, harness: t.harness, model: t.model, provider: t.provider, effort: t.effort })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { rigs, hosts, units })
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
                let t = Table {
                    harness: r.harness.clone(),
                    model: r.model.clone(),
                    provider: r.provider.clone(),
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
}
