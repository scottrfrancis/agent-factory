//! Prompt layers (docs/plan.md#prompt-layers): every seat's prompt is built
//! from four layers kept in `prompts/`. This is Strategy at the prompt level:
//! the recipe is the fixed contract, and the harness and model adapters are
//! interchangeable strategies around it.
//!
//! - The recipe says what to produce: `recipe/plan.md` then `recipe/build.md`
//!   for a solver, `recipe/validator.md` for the validator. It is written to
//!   the workspace as both `AGENTS.md` and `CLAUDE.md`.
//! - The harness adapter, `harness/<harness>.md`, says how to work in the
//!   harness.
//! - The model adapter, `model/<model>.md`, says how the model works best,
//!   with its settings in `model/<model>.toml`, one table per harness.
//! - The user template, `user/<harness>.md` or `user/validator.md`, is the
//!   job, with `{year}`, `{day}`, `{part}` and `{feedback}` filled.
//!
//! The adapters are appended to the harness's own system prompt through the
//! harness's channel, and the settings become its flags or overrides
//! ([`harness_flags`]). Each record row holds the SHA-256 of the four layers
//! ([`Hashes`]).
//!
//! A two-unit seat on BladeRunner14 (B-71) splits the recipe: its plan unit gets
//! `recipe/plan.md` and `user/<harness>-plan.md`, its build unit `recipe/build.md` and
//! `user/<harness>-build.md`, and the plan unit's settings come from the model's `[plan]`
//! table ([`Units`]).

use std::fs;
use std::path::{Path, PathBuf};

/// Where a Claude Code seat's appended system prompt is mounted, read-only.
pub const RIG_LAYERS: &str = "/layers";
/// The file under [`RIG_LAYERS`] holding the adapters a Claude Code seat appends.
pub const APPEND_FILE: &str = "append-system-prompt.md";

/// The four hashes a record row holds, each 64 lowercase hex characters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hashes {
    pub recipe: String,
    pub harness_adapter: String,
    pub model_adapter: String,
    pub user_template: String,
}

impl Hashes {
    /// The hashes as the record's fields.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "recipe_sha256": self.recipe,
            "harness_adapter_sha256": self.harness_adapter,
            "model_adapter_sha256": self.model_adapter,
            "user_template_sha256": self.user_template,
        })
    }

    /// Reads [`Hashes::to_json`]; a missing field is empty.
    pub fn from_json(v: &serde_json::Value) -> Self {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Hashes {
            recipe: s("recipe_sha256"),
            harness_adapter: s("harness_adapter_sha256"),
            model_adapter: s("model_adapter_sha256"),
            user_template: s("user_template_sha256"),
        }
    }
}

/// A seat's role, which picks its recipe and user template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Solver,
    Validator,
}

/// The built-in text of a layer, used when its file is absent from `prompts/`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fallbacks<'a> {
    pub recipe: &'a str,
    pub user_template: &'a str,
}

/// One seat's four layers, read from `prompts/`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layers {
    pub harness: String,
    /// The bytes written to the workspace as `AGENTS.md` and `CLAUDE.md`.
    pub recipe: String,
    pub harness_adapter: String,
    pub model_adapter: String,
    /// The model's settings for this harness, as (key, TOML value).
    pub settings: Vec<(String, toml::Value)>,
    /// The model's `[server]` table, for a seat on BladeRunner14 ([`server_table`]).
    pub server: Option<serde_json::Value>,
    /// The model's `[omp]` keys for a seat on BladeRunner14 ([`omp_table`]).
    pub omp: Option<serde_json::Value>,
    pub user_template: String,
    pub hashes: Hashes,
}

/// The directories searched for `prompts/`, in order.
pub fn roots(home: &Path) -> Vec<PathBuf> {
    vec![PathBuf::from("prompts"), home.join("prompts")]
}

fn read_layer(roots: &[PathBuf], rel: &str) -> Option<Vec<u8>> {
    roots.iter().find_map(|r| fs::read(r.join(rel)).ok())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The settings keys each harness takes from a model's table.
fn setting_keys(harness: &str) -> &'static [&'static str] {
    match harness {
        "claude-code" => &["effort"],
        "pi" | "omp" => &["thinking"],
        "codex" => &["model_reasoning_effort", "model_context_window"],
        _ => &[],
    }
}

/// The settings for `harness` from a model's TOML, in the order
/// [`setting_keys`] lists them. An absent or unreadable table gives none.
pub fn settings_of(toml_text: &str, harness: &str) -> Vec<(String, toml::Value)> {
    let Ok(table) = toml_text.parse::<toml::Table>() else { return Vec::new() };
    let Some(t) = table.get(harness).and_then(toml::Value::as_table) else { return Vec::new() };
    setting_keys(harness)
        .iter()
        .filter_map(|k| t.get(*k).map(|v| (k.to_string(), v.clone())))
        .collect()
}

/// The keys of a model's `[omp]` table that `af-remote` reads on BladeRunner14 (B-65), with `lsp`,
/// which starts omp with its language server (B-101), and `system_prompt`, which may give omp the
/// layers as its whole system prompt (B-100). `thinking` is not among them: it travels as
/// `seat.json`'s own field.
pub const OMP_REMOTE_KEYS: [&str; 6] = ["context_window", "max_tokens", "tools", "overlay", "lsp", "system_prompt"];

/// The words a model's `[omp]` `system_prompt` may be (B-100): `append`, the default, which adds
/// the layers to omp's own system prompt, and `replace`, which gives omp the layers in its place.
pub const SYSTEM_PROMPT_WORDS: [&str; 2] = ["append", "replace"];

/// pi's and omp's flag for the layers' text or file: `--append-system-prompt`, or omp's
/// `--system-prompt` when the layers replace its own system prompt (B-100).
pub fn system_prompt_flag(replace: bool) -> &'static str {
    if replace { "--system-prompt" } else { "--append-system-prompt" }
}

/// The word [`harness_flags`] puts first among an omp seat's flags when its model's `[omp]` table
/// sets `lsp = true` (B-101). It is no argument of omp's: the Docker runner takes it out of the
/// flags and starts omp without `--no-lsp`.
pub const OMP_LSP: &str = "--af-omp-lsp";

/// A TOML value as JSON: a datetime as its text, a float that JSON cannot hold as null.
pub fn toml_to_json(v: &toml::Value) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        toml::Value::String(s) => J::String(s.clone()),
        toml::Value::Integer(n) => J::from(*n),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f).map_or(J::Null, J::Number),
        toml::Value::Boolean(b) => J::Bool(*b),
        toml::Value::Datetime(d) => J::String(d.to_string()),
        toml::Value::Array(a) => J::Array(a.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => J::Object(t.iter().map(|(k, v)| (k.clone(), toml_to_json(v))).collect()),
    }
}

/// A model's `[server]` table as JSON, as it stands: the settings of the model server on
/// BladeRunner14 (B-65), which `af-remote` checks. `None` without one.
pub fn server_table(toml_text: &str) -> Option<serde_json::Value> {
    let table = toml_text.parse::<toml::Table>().ok()?;
    table.get("server").map(toml_to_json)
}

/// The [`OMP_REMOTE_KEYS`] a model's `[omp]` table sets, as a JSON object; `None` when it sets
/// none of them.
pub fn omp_table(toml_text: &str) -> Option<serde_json::Value> {
    let table = toml_text.parse::<toml::Table>().ok()?;
    omp_keys(table.get("omp")?.as_table()?)
}

/// The [`OMP_REMOTE_KEYS`] an `[omp]` table sets, as [`omp_table`] gives them.
fn omp_keys(omp: &toml::Table) -> Option<serde_json::Value> {
    let keys: serde_json::Map<String, serde_json::Value> =
        omp.iter().filter(|(k, _)| OMP_REMOTE_KEYS.contains(&k.as_str())).map(|(k, v)| (k.clone(), toml_to_json(v))).collect();
    (!keys.is_empty()).then_some(serde_json::Value::Object(keys))
}

/// A two-unit seat's plan unit settings from a model's TOML (B-71): `seat.json`'s `plan` object,
/// with `[plan]`'s `wall_seconds`, the `thinking` of `[plan.<harness>]` (`default` when it sets
/// none), and `[plan.server]` and `[plan.omp]` read as [`server_table`] and [`omp_table`] read
/// `[server]` and `[omp]`. A model without `[plan]`, or without a whole `wall_seconds` in it, is
/// an error that names what is missing.
pub fn plan_table(toml_text: &str, harness: &str) -> Result<serde_json::Value, String> {
    let table = toml_text.parse::<toml::Table>().map_err(|e| format!("the model's settings do not parse: {e}"))?;
    let plan = table.get("plan").and_then(toml::Value::as_table).ok_or("the model has no [plan] table")?;
    let wall = plan.get("wall_seconds").ok_or("the model's [plan] table has no wall_seconds")?;
    let wall = wall.as_integer().filter(|n| *n > 0).ok_or("the model's [plan] wall_seconds is not a whole number of seconds")?;
    let thinking = plan
        .get(harness)
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("thinking"))
        .and_then(toml::Value::as_str)
        .unwrap_or(crate::remote::THINKING_DEFAULT);
    let mut v = serde_json::json!({ "thinking": thinking, "wall_seconds": wall });
    if let Some(server) = plan.get("server") {
        v["server"] = toml_to_json(server);
    }
    if let Some(omp) = plan.get("omp").and_then(toml::Value::as_table).and_then(omp_keys) {
        v["omp"] = omp;
    }
    Ok(v)
}

/// A two-unit seat's own layers (B-71): the recipe's halves, each unit's user template, and the
/// plan unit's settings ([`plan_table`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Units {
    pub plan_recipe: String,
    pub build_recipe: String,
    pub plan_template: String,
    pub build_template: String,
    pub plan: serde_json::Value,
}

impl Units {
    /// Reads them from the first of `roots` that holds each file. A missing user template, or a
    /// model without its `[plan]` settings, is an error that names it.
    pub fn load(roots: &[PathBuf], harness: &str, model: &str) -> Result<Units, String> {
        let template = |unit: &str| {
            let rel = format!("user/{harness}-{unit}.md");
            read_layer(roots, &rel).map(|b| text(&b)).ok_or_else(|| format!("a two-unit seat needs prompts/{rel}, which is missing"))
        };
        let model_toml = read_layer(roots, &format!("model/{model}.toml")).unwrap_or_default();
        Ok(Units {
            plan_template: template("plan")?,
            build_template: template("build")?,
            plan: plan_table(&text(&model_toml), harness)?,
            plan_recipe: text(&read_layer(roots, "recipe/plan.md").unwrap_or_default()),
            build_recipe: text(&read_layer(roots, "recipe/build.md").unwrap_or_default()),
        })
    }

    /// The build unit's layers from the seat's `layers`: its user template, with the harness and
    /// model adapters appended as for a one-unit seat, the bytes both units' layers hold. The user
    /// template's hash is that of the plan unit's then the build unit's. The recipe's stays that
    /// of both halves, which the seat runs in turn.
    pub fn build_layers(&self, layers: &Layers) -> Layers {
        let mut l = layers.clone();
        l.user_template = self.build_template.clone();
        l.hashes.user_template = sha256_hex(format!("{}{}", self.plan_template, self.build_template).as_bytes());
        l
    }
}

impl Layers {
    /// Reads a seat's layers from the first of `roots` that holds each
    /// file. A recipe or user template that is absent everywhere takes its
    /// fallback; an absent adapter is empty, and absent settings pass nothing.
    pub fn load(roots: &[PathBuf], role: Role, harness: &str, model: &str, fallbacks: Fallbacks<'_>) -> Layers {
        let recipe = match role {
            Role::Solver => match (read_layer(roots, "recipe/plan.md"), read_layer(roots, "recipe/build.md")) {
                (None, None) => fallbacks.recipe.as_bytes().to_vec(),
                (plan, build) => [plan.unwrap_or_default(), build.unwrap_or_default()].concat(),
            },
            Role::Validator => {
                read_layer(roots, "recipe/validator.md").unwrap_or_else(|| fallbacks.recipe.as_bytes().to_vec())
            }
        };
        let user = match role {
            Role::Solver => format!("user/{harness}.md"),
            Role::Validator => "user/validator.md".to_string(),
        };
        let user_template = read_layer(roots, &user).unwrap_or_else(|| fallbacks.user_template.as_bytes().to_vec());
        Self::around(roots, harness, model, recipe, user_template)
    }

    /// A graph node's layers (B-78): `recipe/<op>.md` as its recipe and `user/<harness>-<op>.md`
    /// as its user template, with the harness's and the model's adapters and settings as
    /// [`Layers::load`] reads them. The graph check has found both files; one gone since is an
    /// error that names it.
    pub fn for_op(roots: &[PathBuf], op: &str, harness: &str, model: &str) -> Result<Layers, String> {
        let read = |rel: String| read_layer(roots, &rel).ok_or_else(|| format!("prompts/{rel} is missing"));
        let recipe = read(format!("recipe/{op}.md"))?;
        let user_template = read(format!("user/{harness}-{op}.md"))?;
        Ok(Self::around(roots, harness, model, recipe, user_template))
    }

    /// The layers around a recipe and a user template: the harness and model adapters, the
    /// model's settings for the harness, and the four hashes.
    fn around(roots: &[PathBuf], harness: &str, model: &str, recipe: Vec<u8>, user_template: Vec<u8>) -> Layers {
        let harness_adapter = read_layer(roots, &format!("harness/{harness}.md")).unwrap_or_default();
        let model_md = read_layer(roots, &format!("model/{model}.md")).unwrap_or_default();
        let model_toml = read_layer(roots, &format!("model/{model}.toml")).unwrap_or_default();
        let mut model_bytes = model_md.clone();
        model_bytes.push(0);
        model_bytes.extend_from_slice(&model_toml);
        let hashes = Hashes {
            recipe: sha256_hex(&recipe),
            harness_adapter: sha256_hex(&harness_adapter),
            model_adapter: sha256_hex(&model_bytes),
            user_template: sha256_hex(&user_template),
        };
        Layers {
            harness: harness.to_string(),
            recipe: text(&recipe),
            harness_adapter: text(&harness_adapter),
            model_adapter: text(&model_md),
            settings: settings_of(&text(&model_toml), harness),
            server: server_table(&text(&model_toml)),
            omp: omp_table(&text(&model_toml)),
            user_template: text(&user_template),
            hashes,
        }
    }

    /// The text appended to the harness's system prompt: the harness adapter,
    /// then the model adapter. An empty adapter adds nothing, so with both
    /// empty there is nothing to append.
    pub fn appended(&self) -> Option<String> {
        let parts: Vec<&str> =
            [self.harness_adapter.as_str(), self.model_adapter.as_str()].into_iter().filter(|t| !t.trim().is_empty()).collect();
        if parts.is_empty() {
            return None;
        }
        let mut out = String::new();
        for p in parts {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(p);
        }
        Some(out)
    }

    /// The user prompt: the template with its placeholders filled.
    pub fn user_prompt(&self, year: u16, day: u8, part: u8, feedback: &str) -> String {
        render_user(&self.user_template, year, day, part, feedback)
    }

    /// The model's `thinking` setting for the harness, which a seat on BladeRunner14 sends in
    /// `seat.json`; `None` when it sets none.
    pub fn thinking(&self) -> Option<String> {
        self.settings.iter().find(|(k, _)| k == "thinking").and_then(|(_, v)| v.as_str()).map(str::to_string)
    }

    /// Whether the model's `[omp]` table sets `lsp = true`, which starts omp with its language
    /// server (B-101). Any other value, or none, leaves it off.
    pub fn lsp(&self) -> bool {
        self.omp.as_ref().and_then(|o| o.get("lsp")) == Some(&serde_json::Value::Bool(true))
    }

    /// Whether the model's `[omp]` table sets `system_prompt = "replace"`, which gives omp the
    /// layers as its whole system prompt (B-100). Any other value, or none, appends them.
    pub fn replaces_system_prompt(&self) -> bool {
        self.omp.as_ref().and_then(|o| o.get("system_prompt")).is_some_and(|v| v == "replace")
    }
}

/// A seat's channel for its `layers` on dev: the harness's flags ([`harness_flags`]), and the
/// text of the file a Claude Code seat finds at `/layers/append-system-prompt.md`, `None` for
/// another harness, which takes its adapters in the flags, or with nothing to append.
pub fn seat_channel(layers: &Layers) -> (Vec<String>, Option<String>) {
    let appended = layers.appended().filter(|_| layers.harness == "claude-code");
    (harness_flags(layers, &format!("{RIG_LAYERS}/{APPEND_FILE}")), appended)
}

/// Fills `{year}`, `{day}` (no padding), `{part}` and `{feedback}` in a
/// user template, in one pass, so text inside the feedback is never filled.
pub fn render_user(template: &str, year: u16, day: u8, part: u8, feedback: &str) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let hit = [("{year}", year.to_string()), ("{day}", day.to_string()), ("{part}", part.to_string()), ("{feedback}", feedback.to_string())]
            .into_iter()
            .find(|(k, _)| tail.starts_with(k));
        match hit {
            Some((k, v)) => {
                out.push_str(&v);
                rest = &tail[k.len()..];
            }
            None => {
                out.push('{');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    let mut out = out.trim_end().to_string();
    out.push('\n');
    out
}

/// A TOML basic string holding `s`.
pub fn toml_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c if c.is_control() => o.push_str(&format!("\\u{:04X}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A setting's value as a flag takes it: a string bare, anything else as written.
fn plain(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::String(s) => Some(s.clone()),
        toml::Value::Integer(n) => Some(n.to_string()),
        toml::Value::Float(f) => Some(f.to_string()),
        toml::Value::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A setting's value as a Codex `-c` override takes it: a TOML value.
fn toml_value(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::String(s) => Some(toml_string(s)),
        other => plain(other),
    }
}

/// The harness's flags for a seat's layers, placed among the harness's own
/// arguments: Claude Code's `--append-system-prompt-file <append_file>` and
/// `--effort`, pi's and omp's `--append-system-prompt <text>` and `--thinking`, and
/// Codex's `-c developer_instructions=<text>` and `-c <key>=<value>`
/// overrides. `append_file` is the path, inside the container, of the file
/// holding [`Layers::appended`]. An empty adapter and an absent setting pass
/// nothing. An omp seat whose model sets `lsp = true` gets [`OMP_LSP`] first, and one whose model
/// sets `system_prompt = "replace"` takes its text with `--system-prompt` ([`system_prompt_flag`]).
pub fn harness_flags(layers: &Layers, append_file: &str) -> Vec<String> {
    let mut out = Vec::new();
    let appended = layers.appended();
    if layers.harness == "omp" && layers.lsp() {
        out.push(OMP_LSP.to_string());
    }
    match layers.harness.as_str() {
        "claude-code" => {
            if appended.is_some() {
                out.extend(["--append-system-prompt-file".to_string(), append_file.to_string()]);
            }
            for (k, v) in &layers.settings {
                if let Some(v) = plain(v) {
                    out.extend([format!("--{k}"), v]);
                }
            }
        }
        "pi" | "omp" => {
            if let Some(text) = appended {
                let replace = layers.harness == "omp" && layers.replaces_system_prompt();
                out.extend([system_prompt_flag(replace).to_string(), text]);
            }
            for (k, v) in &layers.settings {
                if let Some(v) = plain(v) {
                    out.extend([format!("--{k}"), v]);
                }
            }
        }
        "codex" => {
            if let Some(text) = appended {
                out.extend(["-c".to_string(), format!("developer_instructions={}", toml_string(&text))]);
            }
            for (k, v) in &layers.settings {
                if let Some(v) = toml_value(v) {
                    out.extend(["-c".to_string(), format!("{k}={v}")]);
                }
            }
        }
        _ => {}
    }
    out
}

/// Whether the recipe hashes of the solver seats on one part are not all equal.
pub fn recipe_mismatch(hashes: &[&str]) -> bool {
    hashes.windows(2).any(|p| p[0] != p[1])
}

/// The SHA-256 of `data` as 64 lowercase hex characters.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.hex()
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

/// A SHA-256 fed in pieces, so a file of many gigabytes, such as line G's model, is hashed
/// without being read whole.
#[derive(Debug, Clone)]
pub struct Sha256 {
    h: [u32; 8],
    /// The bytes not yet hashed, less than one 64-byte block.
    pending: Vec<u8>,
    len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Sha256 {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            pending: Vec::with_capacity(64),
            len: 0,
        }
    }

    fn block(&mut self, chunk: &[u8]) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = self.h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in self.h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }

    /// Hashes `data` after everything before it.
    pub fn update(&mut self, mut data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        if !self.pending.is_empty() {
            let take = (64 - self.pending.len()).min(data.len());
            self.pending.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.pending.len() < 64 {
                return;
            }
            let block = std::mem::take(&mut self.pending);
            self.block(&block);
        }
        let mut chunks = data.chunks_exact(64);
        for c in &mut chunks {
            self.block(c);
        }
        self.pending.extend_from_slice(chunks.remainder());
    }

    /// The digest of everything hashed, as 64 lowercase hex characters.
    pub fn hex(mut self) -> String {
        let bits = self.len.wrapping_mul(8);
        let mut tail = vec![0x80u8];
        while (self.pending.len() + tail.len()) % 64 != 56 {
            tail.push(0);
        }
        tail.extend_from_slice(&bits.to_be_bytes());
        let len = self.len;
        self.update(&tail);
        self.len = len;
        debug_assert!(self.pending.is_empty());
        self.h.iter().map(|x| format!("{x:08x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let two_blocks = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha256_hex(two_blocks), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn sha256_fed_in_pieces_matches_the_whole() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 251) as u8).collect();
        let whole = sha256_hex(&data);
        for cut in [0, 1, 55, 56, 63, 64, 65, 127, 128, 500, 999, 1000] {
            let mut h = Sha256::new();
            h.update(&data[..cut]);
            h.update(&data[cut..]);
            assert_eq!(h.hex(), whole, "cut at {cut}");
        }
        let mut h = Sha256::new();
        for b in &data {
            h.update(std::slice::from_ref(b));
        }
        assert_eq!(h.hex(), whole, "a byte at a time");
        let million_a = vec![b'a'; 1_000_000];
        assert_eq!(sha256_hex(&million_a), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn the_user_template_is_filled_once() {
        let t = "Y{year} D{day} P{part} {x} F<{feedback}>\n";
        assert_eq!(render_user(t, 2023, 5, 2, "{day}"), "Y2023 D5 P2 {x} F<{day}>\n");
        assert_eq!(render_user("A\n{feedback}\n", 2026, 1, 1, ""), "A\n");
    }

    fn layers(harness: &str, h: &str, m: &str, toml: &str) -> Layers {
        Layers {
            harness: harness.into(),
            harness_adapter: h.into(),
            model_adapter: m.into(),
            settings: settings_of(toml, harness),
            ..Layers::default()
        }
    }

    #[test]
    fn each_harness_gets_its_own_channel() {
        let t = "[claude-code]\neffort = \"high\"\n[pi]\nthinking = \"low\"\n[codex]\nmodel_reasoning_effort = \"low\"\nmodel_context_window = 5\n";
        assert_eq!(
            harness_flags(&layers("claude-code", "H\n", "M\n", t), "/layers/a.md"),
            ["--append-system-prompt-file", "/layers/a.md", "--effort", "high"]
        );
        assert_eq!(harness_flags(&layers("pi", "H\n", "", t), "x"), ["--append-system-prompt", "H\n", "--thinking", "low"]);
        assert_eq!(
            harness_flags(&layers("codex", "H", "M\n", t), "x"),
            ["-c", "developer_instructions=\"H\\nM\\n\"", "-c", "model_reasoning_effort=\"low\"", "-c", "model_context_window=5"]
        );
    }

    #[test]
    fn only_an_omp_seat_whose_model_sets_lsp_true_gets_the_lsp_word_first() {
        let with = |harness: &str, lsp: serde_json::Value| Layers {
            omp: Some(serde_json::json!({ "lsp": lsp })),
            ..layers(harness, "H\n", "", "[omp]\nthinking = \"low\"\n")
        };
        assert_eq!(harness_flags(&with("omp", true.into()), "x"), [OMP_LSP, "--append-system-prompt", "H\n", "--thinking", "low"]);
        for (h, lsp) in [("omp", false.into()), ("omp", "yes".into()), ("pi", true.into())] {
            assert!(!harness_flags(&with(h, lsp), "x").iter().any(|f| f == OMP_LSP), "{h}");
        }
    }

    #[test]
    fn empty_adapters_and_absent_settings_pass_nothing() {
        for h in ["claude-code", "pi", "codex"] {
            assert!(harness_flags(&layers(h, "", "", "[claude-code]\n[pi]\n[codex]\n"), "x").is_empty(), "{h}");
            assert!(harness_flags(&layers(h, "", "", ""), "x").is_empty(), "{h}");
        }
    }

    #[test]
    fn the_server_table_goes_to_the_laptop_as_json_unchanged() {
        let t = "[omp]\nthinking = \"high\"\n[server]\nkind = \"llama\"\nargs = [\"--ctx-size\", \"65536\"]\nflag = true\nn = 3\nf = 0.5\n[server.env]\nLLAMA_ARG_X = \"on\"\n";
        assert_eq!(
            server_table(t),
            Some(serde_json::json!({ "kind": "llama", "args": ["--ctx-size", "65536"], "flag": true, "n": 3, "f": 0.5, "env": { "LLAMA_ARG_X": "on" } }))
        );
        assert_eq!(server_table("[server]\nkind = \"relay\"\nupstream = \"http://h:8000\"\n"), Some(serde_json::json!({ "kind": "relay", "upstream": "http://h:8000" })));
        assert_eq!(server_table("[omp]\nthinking = \"high\"\n"), None);
        assert_eq!(server_table("not toml ["), None);
        assert_eq!(server_table("server = \"llama\"\n"), Some(serde_json::json!("llama")), "af-remote refuses what is not a table");
        assert_eq!(server_table("[server]\nat = 2026-12-07T09:00:00Z\n"), Some(serde_json::json!({ "at": "2026-12-07T09:00:00Z" })));
    }

    #[test]
    fn the_omp_table_sends_only_the_laptops_keys_and_never_thinking() {
        let t = "[omp]\nthinking = \"high\"\ncontext_window = 65536\nmax_tokens = 8192\ntools = [\"read\", \"bash\"]\nother = 1\n[omp.overlay.compaction]\nthreshold = 0.5\n";
        assert_eq!(
            omp_table(t),
            Some(serde_json::json!({ "context_window": 65536, "max_tokens": 8192, "tools": ["read", "bash"], "overlay": { "compaction": { "threshold": 0.5 } } }))
        );
        assert_eq!(omp_table("[omp]\nmax_tokens = 1\n"), Some(serde_json::json!({ "max_tokens": 1 })));
        for none in ["[omp]\nthinking = \"high\"\n", "[omp]\n", "", "[pi]\ntools = [\"read\"]\n", "omp = 1\n"] {
            assert_eq!(omp_table(none), None, "{none:?}");
        }
    }

    #[test]
    fn the_layers_hold_the_models_server_and_omp_tables() {
        let d = std::env::temp_dir().join(format!("prompts-tables-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("model")).unwrap();
        fs::write(d.join("model/m.toml"), "[omp]\nthinking = \"high\"\ntools = [\"read\"]\n[server]\nkind = \"llama\"\n").unwrap();
        let l = Layers::load(&[d.clone()], Role::Solver, "omp", "m", Fallbacks::default());
        assert_eq!(l.server, Some(serde_json::json!({ "kind": "llama" })));
        assert_eq!(l.omp, Some(serde_json::json!({ "tools": ["read"] })));
        assert_eq!(l.settings.len(), 1, "thinking is still the harness's flag: {:?}", l.settings);
        let none = Layers::load(&[d], Role::Solver, "omp", "absent", Fallbacks::default());
        assert_eq!((none.server, none.omp), (None, None));
    }

    #[test]
    fn a_nodes_layers_are_its_ops_recipe_part_and_user_prompt_around_its_adapters() {
        let d = std::env::temp_dir().join(format!("prompts-for-op-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (rel, text) in [
            ("recipe/review.md", "REVIEW\n"),
            ("recipe/plan.md", "PLAN\n"),
            ("user/codex-review.md", "review {day}\n"),
            ("user/codex.md", "whole\n"),
            ("harness/codex.md", "H\n"),
            ("model/kimi-k3.md", "M\n"),
            ("model/kimi-k3.toml", "[codex]\nmodel_reasoning_effort = \"low\"\n"),
        ] {
            let p = d.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let l = Layers::for_op(&[d.clone()], "review", "codex", "kimi-k3").unwrap();
        assert_eq!((l.recipe.as_str(), l.user_template.as_str()), ("REVIEW\n", "review {day}\n"));
        assert_eq!((l.harness.as_str(), l.appended().as_deref()), ("codex", Some("H\nM\n")));
        assert_eq!(l.settings.len(), 1);
        assert_eq!(l.hashes.recipe, sha256_hex(b"REVIEW\n"));
        assert_eq!(l.hashes.user_template, sha256_hex(b"review {day}\n"));
        assert_eq!(l.hashes.harness_adapter, sha256_hex(b"H\n"));
        let e = Layers::for_op(&[d.clone()], "build", "codex", "kimi-k3").unwrap_err();
        assert!(e.contains("prompts/recipe/build.md"), "{e}");
        let e = Layers::for_op(&[d], "plan", "codex", "kimi-k3").unwrap_err();
        assert!(e.contains("prompts/user/codex-plan.md"), "{e}");
    }

    #[test]
    fn a_mismatch_is_any_two_recipes_that_differ() {
        assert!(!recipe_mismatch(&[]));
        assert!(!recipe_mismatch(&["a", "a"]));
        assert!(recipe_mismatch(&["a", "b", "a"]));
    }

    const PLAN_TOML: &str = "[omp]\nthinking = \"off\"\n[plan]\nwall_seconds = 300\n[plan.omp]\nthinking = \"high\"\ncontext_window = 32768\nother = 1\n[plan.server]\nkind = \"llama\"\nargs = [\"--jinja\"]\n";

    #[test]
    fn the_plan_table_reads_the_plan_units_settings_as_the_seats_own_are_read() {
        assert_eq!(
            plan_table(PLAN_TOML, "omp"),
            Ok(serde_json::json!({ "thinking": "high", "wall_seconds": 300, "server": { "kind": "llama", "args": ["--jinja"] }, "omp": { "context_window": 32768 } }))
        );
        assert_eq!(plan_table("[plan]\nwall_seconds = 60\n", "omp"), Ok(serde_json::json!({ "thinking": "default", "wall_seconds": 60 })));
        assert_eq!(
            plan_table("[plan]\nwall_seconds = 60\n[plan.omp]\nthinking = \"low\"\n", "omp"),
            Ok(serde_json::json!({ "thinking": "low", "wall_seconds": 60 })),
            "an [omp] table with no laptop keys sends no omp"
        );
        assert_eq!(plan_table("[plan]\nwall_seconds = 60\n[plan.pi]\nthinking = \"low\"\n", "omp").unwrap()["thinking"], "default", "the seat's own harness");
        for (toml, word) in [
            ("[omp]\nthinking = \"off\"\n", "[plan]"),
            ("plan = 3\n", "[plan]"),
            ("[plan]\n[plan.omp]\nthinking = \"high\"\n", "wall_seconds"),
            ("[plan]\nwall_seconds = 0\n", "wall_seconds"),
            ("[plan]\nwall_seconds = \"300\"\n", "wall_seconds"),
            ("[plan]\nwall_seconds = 1.5\n", "wall_seconds"),
            ("not toml [", "settings"),
        ] {
            let e = plan_table(toml, "omp").expect_err(toml);
            assert!(e.contains(word), "{toml:?}: {e}");
        }
    }

    #[test]
    fn a_two_unit_seat_needs_each_units_user_prompt_and_its_models_plan() {
        let d = std::env::temp_dir().join(format!("prompts-units-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for sub in ["model", "user", "recipe"] {
            fs::create_dir_all(d.join(sub)).unwrap();
        }
        fs::write(d.join("model/m.toml"), PLAN_TOML).unwrap();
        fs::write(d.join("recipe/plan.md"), "PLAN HALF\n").unwrap();
        fs::write(d.join("recipe/build.md"), "BUILD HALF\n").unwrap();
        fs::write(d.join("user/omp-plan.md"), "plan {day}\n").unwrap();
        let roots = [d.clone()];
        let e = Units::load(&roots, "omp", "m").unwrap_err();
        assert!(e.contains("prompts/user/omp-build.md"), "{e}");
        fs::write(d.join("user/omp-build.md"), "build {day}\n").unwrap();
        let u = Units::load(&roots, "omp", "m").unwrap();
        assert_eq!((u.plan_recipe.as_str(), u.build_recipe.as_str()), ("PLAN HALF\n", "BUILD HALF\n"));
        assert_eq!((u.plan_template.as_str(), u.build_template.as_str()), ("plan {day}\n", "build {day}\n"));
        assert_eq!(u.plan["wall_seconds"], 300);
        let e = Units::load(&roots, "omp", "absent").unwrap_err();
        assert!(e.contains("[plan]"), "a model without settings: {e}");
        fs::remove_file(d.join("user/omp-plan.md")).unwrap();
        assert!(Units::load(&roots, "omp", "m").unwrap_err().contains("prompts/user/omp-plan.md"));
    }

    #[test]
    fn the_build_units_layers_append_the_model_adapter_alone_and_hash_both_templates() {
        let u = Units {
            plan_recipe: "P".into(),
            build_recipe: "B".into(),
            plan_template: "plan\n".into(),
            build_template: "build {day}\n".into(),
            plan: serde_json::json!({}),
        };
        let mut l = layers("omp", "HARNESS\n", "MODEL\n", "");
        l.recipe = "PB".into();
        l.user_template = "one unit\n".into();
        l.hashes = Hashes { recipe: "r".into(), harness_adapter: "h".into(), model_adapter: "m".into(), user_template: "u".into() };
        let b = u.build_layers(&l);
        assert_eq!(b.appended().as_deref(), Some("HARNESS\nMODEL\n"), "both adapters, as for a one-unit seat");
        assert_eq!(b.user_prompt(2026, 5, 1, ""), "build 5\n");
        assert_eq!(b.recipe, "PB", "the recipe is both halves, run in turn");
        assert_eq!(b.hashes.recipe, "r");
        assert_eq!(b.hashes.model_adapter, "m");
        assert_eq!(b.hashes.harness_adapter, "h");
        assert_eq!(b.hashes.user_template, sha256_hex(b"plan\nbuild {day}\n"));
    }
}
