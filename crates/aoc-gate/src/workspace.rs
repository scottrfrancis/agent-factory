//! The one binary in a rig's workspace (docs/plan.md#gate).
//!
//! A rig's crate is a single package, or a cargo workspace of the shared
//! `common` library and the day's binary. The gate runs the one binary target
//! among the workspace's members, the executable cargo builds in
//! `<target_directory>/release/` and the controller ran. No binary, or more
//! than one, is `build-failed` with the reason.

use std::path::PathBuf;

use serde_json::Value;

use crate::Error;

/// The release executable named by `metadata`, the output of
/// `cargo metadata --offline --no-deps --format-version 1` in the rig's crate
/// directory.
///
/// Text that is not cargo metadata is [`Error::Host`]. A workspace with no
/// binary target, or with more than one, is [`Error::Build`] with the reason.
pub fn release_binary(metadata: &str) -> Result<PathBuf, Error> {
    let v: Value = serde_json::from_str(metadata).map_err(|e| bad(&e.to_string()))?;
    let target = v["target_directory"].as_str().ok_or_else(|| bad("no target_directory"))?;
    let packages = v["packages"].as_array().ok_or_else(|| bad("no packages"))?;
    let members: Option<Vec<&str>> =
        v["workspace_members"].as_array().map(|ms| ms.iter().filter_map(Value::as_str).collect());

    let mut bins: Vec<(String, String)> = Vec::new();
    for p in packages {
        let id = p["id"].as_str().unwrap_or_default();
        if members.as_ref().is_some_and(|ms| !ms.contains(&id)) {
            continue;
        }
        let package = p["name"].as_str().unwrap_or_default();
        for t in p["targets"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let is_bin = t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "bin"));
            if let (true, Some(name)) = (is_bin, t["name"].as_str()) {
                bins.push((package.to_string(), name.to_string()));
            }
        }
    }

    match bins.as_slice() {
        [] => Err(Error::Build("the workspace has no binary target".into())),
        [(_, name)] => Ok(PathBuf::from(target).join("release").join(name)),
        many => {
            let names: Vec<String> = many.iter().map(|(p, b)| format!("{b} (package {p})")).collect();
            Err(Error::Build(format!("the workspace has {} binary targets: {}", many.len(), names.join(", "))))
        }
    }
}

fn bad(why: &str) -> Error {
    Error::Host(format!("cargo metadata: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(packages: &str, members: &str) -> String {
        format!(r#"{{"target_directory":"/w/target","packages":[{packages}],"workspace_members":[{members}]}}"#)
    }

    fn pkg(id: &str, name: &str, targets: &[(&str, &str)]) -> String {
        let ts: Vec<String> = targets.iter().map(|(k, n)| format!(r#"{{"kind":["{k}"],"name":"{n}"}}"#)).collect();
        format!(r#"{{"id":"{id}","name":"{name}","targets":[{}]}}"#, ts.join(","))
    }

    #[test]
    fn one_binary_among_libraries_and_examples() {
        let m = meta(
            &[pkg("c", "common", &[("lib", "common")]), pkg("d", "day01", &[("bin", "day01"), ("example", "x")])]
                .join(","),
            r#""c","d""#,
        );
        assert_eq!(release_binary(&m).unwrap(), PathBuf::from("/w/target/release/day01"));
    }

    #[test]
    fn a_package_outside_the_members_is_not_counted() {
        let m = meta(&[pkg("d", "day01", &[("bin", "day01")]), pkg("o", "other", &[("bin", "other")])].join(","), r#""d""#);
        assert_eq!(release_binary(&m).unwrap(), PathBuf::from("/w/target/release/day01"));
    }

    #[test]
    fn two_binaries_name_both() {
        let m = meta(&pkg("d", "day01", &[("bin", "a"), ("bin", "b")]), r#""d""#);
        match release_binary(&m) {
            Err(Error::Build(why)) => assert!(why.contains("a (package day01)") && why.contains("b (package day01)")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_binary_is_build_failed() {
        let m = meta(&pkg("c", "common", &[("lib", "common")]), r#""c""#);
        assert!(matches!(release_binary(&m), Err(Error::Build(w)) if !w.is_empty()));
    }

    #[test]
    fn malformed_metadata_is_a_host_error() {
        assert!(matches!(release_binary(r#"{"packages":[]}"#), Err(Error::Host(_))));
        assert!(matches!(release_binary(r#"{"target_directory":"/t"}"#), Err(Error::Host(_))));
    }
}
