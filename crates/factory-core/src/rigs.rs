//! The rig config, `config/rigs.toml`: one `[rigs.<name>]` table per rig.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::thread::is_rig_name;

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
}

impl RigConfig {
    /// Parses the TOML. Unknown keys, missing or mistyped keys, empty values,
    /// a rig name outside its pattern and a config with no rigs are errors.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let file: File = toml::from_str(text).map_err(|e| Error::RigConfig(e.message().to_string()))?;
        if file.rigs.is_empty() {
            return Err(Error::RigConfig("no rigs".into()));
        }
        let rigs = file
            .rigs
            .into_iter()
            .map(|(name, t)| {
                if !is_rig_name(&name) {
                    return Err(Error::RigConfig(format!("rig name {name:?} does not match ^[a-z][a-z0-9-]{{0,31}}$")));
                }
                let values = [&name, &t.harness, &t.model, &t.provider];
                if values.iter().chain(t.effort.as_ref().iter()).any(|v| v.trim().is_empty()) {
                    return Err(Error::RigConfig(format!("rig {name:?} has an empty value")));
                }
                Ok(Rig { name, harness: t.harness, model: t.model, provider: t.provider, effort: t.effort })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { rigs })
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
}
