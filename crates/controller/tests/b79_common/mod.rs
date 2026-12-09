//! Shared by B-79's acceptance tests: reading a rig container's docker argv (its mounts, its
//! environment and omp's flags), the shell function the fake `docker`s use to keep a copy of
//! each mount's source as it is when the container starts, and a reader for the YAML omp's
//! files are written in.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Where an omp seat's home is mounted, and its models file there.
pub const OMP_HOME: &str = "/home/rig/.omp";
pub const MODELS_YML: &str = "/home/rig/.omp/agent/models.yml";

/// A shell function for a fake `docker`: `keep_mounts DIR ARG...` copies the source of each mount
/// in ARG... to `DIR/mount.<n>`, numbering the mounts from 1 in the order [`mounts`] reads them.
/// A source that does not exist is not copied.
pub const KEEP_MOUNTS: &str = r#"keep_mounts() {
  km_dir=$1; shift
  km_n=0; km_prev=
  for km_a in "$@"; do
    km_m=
    case "$km_prev" in --mount|-v|--volume) km_m=$km_a;; esac
    case "$km_a" in --mount=*|--volume=*) km_m=${km_a#*=};; esac
    if [ -n "$km_m" ]; then
      km_n=$((km_n + 1))
      case "$km_m" in
        *=*) km_src=$(printf '%s\n' "$km_m" | tr ',' '\n' | sed -n -e 's/^src=//p' -e 's/^source=//p' | head -n 1);;
        *) km_src=${km_m%%:*};;
      esac
      if [ -n "$km_src" ] && [ -e "$km_src" ]; then cp -R "$km_src" "$km_dir/mount.$km_n"; fi
    fi
    km_prev=$km_a
  done
}
"#;

/// An argv a fake kept NUL-separated.
pub fn read_argv(path: &Path) -> Vec<String> {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut argv: Vec<String> = String::from_utf8(bytes).unwrap().split('\0').map(String::from).collect();
    if argv.last().is_some_and(String::is_empty) {
        argv.pop();
    }
    argv
}

pub fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(String::as_str)
}

/// Where omp's command starts in a docker argv: the word `omp` followed by `-p`.
pub fn omp_at(argv: &[String]) -> Option<usize> {
    argv.windows(2).position(|w| w[0] == "omp" && w[1] == "-p")
}

/// The `NAME=value` words docker passes into the container with `--env`, `-e` or `--env=`, among
/// docker's own options in `docker_args`.
pub fn envs(docker_args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in docker_args.iter().enumerate() {
        if i > 0 && matches!(docker_args[i - 1].as_str(), "--env" | "-e") {
            out.push(a.clone());
        } else if let Some(v) = a.strip_prefix("--env=") {
            out.push(v.to_string());
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct Mount {
    /// The mount's place among the argv's mounts, from 1: a fake's copy is `mount.<n>`.
    pub n: usize,
    pub src: String,
    pub dst: String,
    pub readonly: bool,
}

/// The mounts in `argv`, in order, read as [`KEEP_MOUNTS`] reads them: the word after `--mount`,
/// `-v` or `--volume`, or after `--mount=` or `--volume=`.
pub fn mounts(argv: &[String]) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for (i, a) in argv.iter().enumerate() {
        let after_flag = i > 0 && matches!(argv[i - 1].as_str(), "--mount" | "-v" | "--volume");
        let spec = if after_flag { Some(a.as_str()) } else { a.strip_prefix("--mount=").or_else(|| a.strip_prefix("--volume=")) };
        let Some(spec) = spec else { continue };
        let n = out.len() + 1;
        let mount = if spec.contains('=') {
            let mut m = Mount { n, src: String::new(), dst: String::new(), readonly: false };
            for field in spec.split(',') {
                let (k, v) = field.split_once('=').map_or((field, None), |(k, v)| (k, Some(v)));
                match k {
                    "src" | "source" => m.src = v.unwrap_or_default().to_string(),
                    "dst" | "destination" | "target" => m.dst = v.unwrap_or_default().to_string(),
                    "readonly" | "ro" => m.readonly = !matches!(v, Some("false") | Some("0")),
                    _ => {}
                }
            }
            m
        } else {
            let parts: Vec<&str> = spec.split(':').collect();
            Mount {
                n,
                src: parts[0].to_string(),
                dst: parts.get(1).copied().unwrap_or_default().to_string(),
                readonly: parts.get(2).is_some_and(|o| o.split(',').any(|x| x == "ro")),
            }
        };
        out.push(mount);
    }
    out
}

/// The mounts at the omp home.
pub fn homes(argv: &[String]) -> Vec<Mount> {
    mounts(argv).into_iter().filter(|m| m.dst.trim_end_matches('/') == OMP_HOME).collect()
}

/// Where a fake kept a container path as it was when the container started, given the
/// directory `kept` that holds its `mount.<n>` copies: under the copy of the mount whose
/// destination holds the path most closely.
pub fn local(argv: &[String], kept: &Path, container_path: &str) -> Option<PathBuf> {
    let all = mounts(argv);
    let m = all
        .iter()
        .filter(|m| {
            let dst = m.dst.trim_end_matches('/');
            !dst.is_empty() && (container_path == dst || container_path.starts_with(&format!("{dst}/")))
        })
        .max_by_key(|m| m.dst.trim_end_matches('/').len())?;
    let rest = container_path[m.dst.trim_end_matches('/').len()..].trim_start_matches('/');
    let base = kept.join(format!("mount.{}", m.n));
    Some(if rest.is_empty() { base } else { base.join(rest) })
}

/// The text of `agent/models.yml` in the omp home as the container found it.
pub fn models_text(argv: &[String], kept: &Path) -> String {
    let path = local(argv, kept, MODELS_YML).unwrap_or_else(|| panic!("nothing is mounted at {OMP_HOME}: {:?}", mounts(argv)));
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{MODELS_YML} is not in the container when it starts ({}): {e}", path.display()))
}

/// The one provider of a models file, by name, with its entry.
pub fn the_provider(text: &str) -> (String, Value) {
    let doc = yaml(text);
    let p = doc.get("providers").and_then(Value::as_object).cloned().unwrap_or_else(|| panic!("models.yml has no providers:\n{text}"));
    assert_eq!(p.len(), 1, "models.yml declares one provider, the proxy:\n{text}");
    p.into_iter().next().unwrap()
}

/// `url` is the proxy's address, with or without `/v1`.
pub fn is_proxy(url: &str, proxy: &str) -> bool {
    let url = url.trim_end_matches('/');
    url == proxy || url == format!("{proxy}/v1")
}

pub fn model_ids(entry: &Value) -> Vec<String> {
    entry["models"]
        .as_array()
        .unwrap_or_else(|| panic!("the provider lists no models: {entry}"))
        .iter()
        .map(|m| m.get("id").and_then(Value::as_str).unwrap_or_else(|| panic!("a model without an id: {m}")).to_string())
        .collect()
}

/// An environment variable's name.
pub fn is_var_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Every `baseUrl` in `v`, at any depth.
pub fn base_urls(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "baseUrl" {
                    out.push(x.as_str().unwrap_or_default().to_string());
                }
                base_urls(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| base_urls(x, out)),
        _ => {}
    }
}

pub fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

// ---- YAML ----------------------------------------------------------------------------------------

/// A YAML document as JSON: JSON itself, or the block style the factory writes (maps, lists of
/// maps or scalars, plain, single- or double-quoted scalars).
pub fn yaml(text: &str) -> Value {
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return v;
    }
    let mut lines: Vec<(usize, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#') && l.trim() != "---")
        .map(|l| (l.len() - l.trim_start().len(), l.trim().to_string()))
        .collect();
    if lines.is_empty() {
        return Value::Null;
    }
    let mut i = 0;
    let indent = lines[0].0;
    block(&mut lines, &mut i, indent)
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn block(lines: &mut [(usize, String)], i: &mut usize, indent: usize) -> Value {
    if is_item(&lines[*i].1) { list(lines, i, indent) } else { map(lines, i, indent) }
}

fn map(lines: &mut [(usize, String)], i: &mut usize, indent: usize) -> Value {
    let mut m = Map::new();
    while *i < lines.len() && lines[*i].0 == indent && !is_item(&lines[*i].1) {
        let Some((k, v)) = key_value(&lines[*i].1) else { panic!("not a YAML key: {:?}", lines[*i].1) };
        *i += 1;
        if !v.is_empty() {
            m.insert(k, scalar(&v));
        } else if *i < lines.len() && (lines[*i].0 > indent || (lines[*i].0 == indent && is_item(&lines[*i].1))) {
            let child = lines[*i].0;
            m.insert(k, block(lines, i, child));
        } else {
            m.insert(k, Value::Null);
        }
    }
    Value::Object(m)
}

fn list(lines: &mut [(usize, String)], i: &mut usize, indent: usize) -> Value {
    let mut out = Vec::new();
    while *i < lines.len() && lines[*i].0 == indent && is_item(&lines[*i].1) {
        let text = lines[*i].1.clone();
        let rest = text[1..].trim_start().to_string();
        if rest.is_empty() {
            *i += 1;
            let child = lines[*i].0;
            out.push(block(lines, i, child));
        } else if key_value(&rest).is_some() {
            // A map whose first key sits on the dash's line; its other keys line up with it.
            let at = indent + (text.len() - rest.len());
            lines[*i] = (at, rest);
            out.push(map(lines, i, at));
        } else {
            out.push(scalar(&rest));
            *i += 1;
        }
    }
    Value::Array(out)
}

/// `key: value` or `key:`, with a plain or quoted key; `None` for a line that is not a key.
fn key_value(line: &str) -> Option<(String, String)> {
    let (key, after) = if let Some(stripped) = line.strip_prefix('"') {
        let end = closing_quote(stripped)?;
        (serde_json::from_str::<String>(&line[..end + 2]).ok()?, &line[end + 2..])
    } else if let Some(stripped) = line.strip_prefix('\'') {
        let end = stripped.find('\'')?;
        (stripped[..end].to_string(), &stripped[end + 1..])
    } else {
        let at = line.char_indices().find(|&(j, c)| c == ':' && line[j + 1..].chars().next().is_none_or(char::is_whitespace))?.0;
        (line[..at].trim().to_string(), &line[at..])
    };
    let value = after.trim_start().strip_prefix(':')?;
    Some((key, value.trim().to_string()))
}

/// The index in `s` of the quote that closes a double-quoted string whose opening quote came
/// just before `s`.
fn closing_quote(s: &str) -> Option<usize> {
    let mut escaped = false;
    for (j, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(j),
            _ => escaped = false,
        }
    }
    None
}

fn scalar(v: &str) -> Value {
    let v = v.trim();
    if v.starts_with('"') {
        let end = closing_quote(&v[1..]).map_or(v.len(), |e| e + 2);
        return serde_json::from_str::<String>(&v[..end]).map_or_else(|_| Value::String(v.to_string()), Value::String);
    }
    if let Some(s) = v.strip_prefix('\'') {
        return Value::String(s.trim_end_matches('\'').replace("''", "'"));
    }
    let v = v.split(" #").next().unwrap_or(v).trim();
    if let Ok(n) = v.parse::<i64>() {
        return json!(n);
    }
    match v {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "~" => Value::Null,
        _ => Value::String(v.to_string()),
    }
}
