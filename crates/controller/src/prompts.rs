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
        let harness_adapter = read_layer(roots, &format!("harness/{harness}.md")).unwrap_or_default();
        let model_md = read_layer(roots, &format!("model/{model}.md")).unwrap_or_default();
        let model_toml = read_layer(roots, &format!("model/{model}.toml")).unwrap_or_default();
        let user = match role {
            Role::Solver => format!("user/{harness}.md"),
            Role::Validator => "user/validator.md".to_string(),
        };
        let user_template = read_layer(roots, &user).unwrap_or_else(|| fallbacks.user_template.as_bytes().to_vec());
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
/// nothing.
pub fn harness_flags(layers: &Layers, append_file: &str) -> Vec<String> {
    let mut out = Vec::new();
    let appended = layers.appended();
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
                out.extend(["--append-system-prompt".to_string(), text]);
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
    fn empty_adapters_and_absent_settings_pass_nothing() {
        for h in ["claude-code", "pi", "codex"] {
            assert!(harness_flags(&layers(h, "", "", "[claude-code]\n[pi]\n[codex]\n"), "x").is_empty(), "{h}");
            assert!(harness_flags(&layers(h, "", "", ""), "x").is_empty(), "{h}");
        }
    }

    #[test]
    fn a_mismatch_is_any_two_recipes_that_differ() {
        assert!(!recipe_mismatch(&[]));
        assert!(!recipe_mismatch(&["a", "a"]));
        assert!(recipe_mismatch(&["a", "b", "a"]));
    }
}
