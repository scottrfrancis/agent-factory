//! Shared by the B-83 acceptance tests (docs/line-backlogs.md 2.2, 2.5, 2.7 and section 5's B-83):
//! a factory checkout as a real git repository with two commits whose prompts, configuration and
//! graph differ and a dirty working tree that differs from both, and a world for the real
//! `controller` binary (B-78's fake `gh` and data repo, a checkout to run in, `$AF_HOME`).
//!
//! The checkout's files carry a variant word, `one` in commit C1 and `two` in commit C2, in every
//! prompt, so a test can tell which commit a rendered byte came from. C2 also changes the model
//! `coder`'s effort setting and the rigs' wall limit. The working tree adds `dirty` to
//! `recipe/plan.md` and `prompts/model/coder.md` without committing.
//!
//! The checkout holds three lines: B, a graph of omp-opus (plan), omp-haiku (build) and codex-kimi
//! (review) nodes on dev; D, one Claude Code session on dev; and G, a two-unit omp seat on the
//! laptop (host `bladerunner`, `units = ["plan", "build"]`).
#![allow(dead_code)]

#[path = "../b78_common/mod.rs"]
pub mod b78;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use controller::prompts::sha256_hex;
use factory_core::PuzzleIssue;
use factory_core::line::{Item, LineReader};

pub use b78::{DATA, HASAMI, World, git};
#[allow(unused_imports)]
pub use b78::temp_dir;

pub const HARNESSES: [&str; 4] = ["claude-code", "pi", "codex", "omp"];
pub const OPS: [&str; 3] = ["plan", "build", "review"];
pub const MODELS: [&str; 6] = ["coder", "claude-opus-5-5", "claude-haiku-5-5", "claude-sonnet-5-5", "kimi-k3", "qwen3.6-35b-a3b-mtp"];

/// The input link of intake's issues, and the line a seat's `puzzle.md` holds in its place.
pub const LINK: &str = "Input: https://github.com/scottrfrancis/agent-factory-data/blob/0123456789abcdef0123456789abcdef01234567/2026/day-05/input.txt";
pub const NO_DOWNLOAD: &str = "Your puzzle input is /puzzle/input.txt. It is complete and exact: there is nothing to download.";
/// The text of the puzzle issues, and the `puzzle.md` a seat reads from it.
pub const TEXT: &str = "Double it.\n\nInput: https://github.com/scottrfrancis/agent-factory-data/blob/0123456789abcdef0123456789abcdef01234567/2026/day-05/input.txt\n";
pub const CLEAN: &str = "Double it.\n\nYour puzzle input is /puzzle/input.txt. It is complete and exact: there is nothing to download.\n";
/// The input the data repo of the b78 world holds for day 5.
pub const INPUT: &str = "21\n";
/// The proxy's address inside the rigs' network, and the network (B-55's main.rs constants).
pub const NETWORK: &str = "af-rigs";
pub const PROXY: &str = "http://litellm:4000";

// ---- the prompt files, by variant ---------------------------------------------------------------

pub fn recipe(v: &str, op: &str) -> String {
    format!("RECIPE-{op}[{v}]\n")
}
pub fn harness_adapter(v: &str, h: &str) -> String {
    format!("HARNESS-ADAPTER-{h}[{v}]\n")
}
pub fn model_adapter(v: &str, m: &str) -> String {
    format!("MODEL-ADAPTER-{m}[{v}]\n")
}
/// `prompts/user/<harness>.md`, a one-session seat's user prompt.
pub fn whole_template(v: &str, h: &str) -> String {
    format!("USER-{h}-WHOLE[{v}] day {{day}} part {{part}} year {{year}}\nFEEDBACK<{{feedback}}>\n")
}
/// `prompts/user/<harness>-<op>.md`, a node's or a unit's user prompt.
pub fn node_template(v: &str, h: &str, op: &str) -> String {
    format!("USER-{h}-{op}[{v}] day {{day}} part {{part}} year {{year}}\nFEEDBACK<{{feedback}}>\n")
}
/// A template filled for day 5 part `part` of 2026.
pub fn filled(template: &str, part: u8, feedback: &str) -> String {
    template.replace("{year}", "2026").replace("{day}", "5").replace("{part}", &part.to_string()).replace("{feedback}", feedback)
}

/// `prompts/model/<model>.toml`: the settings of each harness the model runs on.
pub fn model_toml(v: &str, m: &str) -> String {
    match m {
        "coder" => format!("[claude-code]\neffort = \"{}\"\n", if v == "one" { "high" } else { "low" }),
        "kimi-k3" => "[codex]\nmodel_reasoning_effort = \"high\"\n".into(),
        "qwen3.6-35b-a3b-mtp" => "[omp]\nthinking = \"high\"\ncontext_window = 65536\nmax_tokens = 8192\n\n[server]\nimage = \"llama:test\"\nctx = 65536\n\n[plan]\nwall_seconds = 900\n\n[plan.omp]\nthinking = \"low\"\n".into(),
        _ => "[omp]\nthinking = \"medium\"\n".into(),
    }
}

pub const CLASSES: &str = "[images]
claude-code = \"af-puzzle:stage0\"
pi = \"af-puzzle:stage0\"
codex = \"af-puzzle:stage0\"
omp = \"af-puzzle:omp\"

[classes]
claude-code-coder = { harness = \"claude-code\", model = \"coder\" }
claude-code-sonnet = { harness = \"claude-code\", model = \"claude-sonnet-5-5\" }
omp-opus = { harness = \"omp\", model = \"claude-opus-5-5\" }
omp-haiku = { harness = \"omp\", model = \"claude-haiku-5-5\" }
omp-qwen = { harness = \"omp\", model = \"qwen3.6-35b-a3b-mtp\" }
codex-kimi = { harness = \"codex\", model = \"kimi-k3\" }
";

pub fn rigs_toml(v: &str) -> String {
    let wall = if v == "one" { 2700 } else { 1800 };
    format!(
        "[limits]\nwall_seconds = {wall}\ntokens = 50000000\nruns = 3\nsolution_seconds = 60\nsolution_memory_mb = 4096\nmin_left_usd = 0.5\n\n[rigs]\nrig-b = {{ graph = \"b\" }}\nrig-d = {{ class = \"claude-code-coder\", provider = \"litellm\" }}\nrig-g = {{ class = \"omp-qwen\", provider = \"llama\", host = \"bladerunner\", units = [\"plan\", \"build\"] }}\n\n[roles]\nvalidator = {{ class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_VALIDATOR\" }}\nexplainer = {{ class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" }}\n"
    )
}

pub fn graph_b(v: &str) -> String {
    format!(
        "# line B [{v}]\nnodes = [\n  {{ id = \"B1\", op = \"plan\",   class = \"omp-opus\",  provider = \"litellm\" }},\n  {{ id = \"B2\", op = \"build\",  class = \"omp-haiku\", provider = \"litellm\" }},\n  {{ id = \"B3\", op = \"review\", class = \"codex-kimi\", provider = \"litellm\" }},\n]\nedges = [\n  {{ from = \"B1\", to = \"B2\", keep = [\"PLAN.md\", \"TESTS.md\"] }},\n  {{ from = \"B2\", to = \"inspect\", keep = \"all\", when = {{ file = \"REVIEW.md\", exists = true }} }},\n  {{ from = \"B2\", to = \"B3\", keep = \"all\" }},\n  {{ from = \"B3\", to = \"B2\", keep = [\"REVIEW.md\"], max = 1, when = {{ file = \"REVIEW.md\", first_line = \"verdict: changes\" }}, feedback = \"Address REVIEW.md.\" }},\n  {{ from = \"B3\", to = \"inspect\", keep = [\"REVIEW.md\"] }},\n]\nrework_from = \"B2\"\nrework_keep = [\"PLAN.md\", \"TESTS.md\"]\n"
    )
}

/// Every file of a checkout at `v`, by path.
pub fn tree(v: &str) -> BTreeMap<String, String> {
    let mut t = BTreeMap::new();
    t.insert("config/rigs.toml".to_string(), rigs_toml(v));
    t.insert("config/classes.toml".to_string(), CLASSES.to_string());
    t.insert("config/graphs/b.toml".to_string(), graph_b(v));
    for op in OPS {
        t.insert(format!("prompts/recipe/{op}.md"), recipe(v, op));
    }
    for h in HARNESSES {
        t.insert(format!("prompts/harness/{h}.md"), harness_adapter(v, h));
        t.insert(format!("prompts/user/{h}.md"), whole_template(v, h));
        for op in OPS {
            t.insert(format!("prompts/user/{h}-{op}.md"), node_template(v, h, op));
        }
    }
    for m in MODELS {
        t.insert(format!("prompts/model/{m}.md"), model_adapter(v, m));
        t.insert(format!("prompts/model/{m}.toml"), model_toml(v, m));
    }
    t
}

// ---- the checkout -----------------------------------------------------------------------------

/// A git checkout with commits C1 (variant `one`) and C2 (variant `two`, HEAD) and an uncommitted
/// change to two files.
pub struct Checkout {
    pub dir: PathBuf,
    /// The full ids of the two commits.
    pub c1: String,
    pub c2: String,
}

pub fn write_tree(dir: &Path, t: &BTreeMap<String, String>) {
    for (rel, text) in t {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
}

impl Checkout {
    pub fn new(root: &Path) -> Checkout {
        let dir = root.join("checkout");
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        write_tree(&dir, &tree("one"));
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "one"]);
        let c1 = git(&dir, &["rev-parse", "HEAD"]);
        write_tree(&dir, &tree("two"));
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "two"]);
        let c2 = git(&dir, &["rev-parse", "HEAD"]);
        fs::write(dir.join("prompts/recipe/plan.md"), "RECIPE-plan[dirty]\n").unwrap();
        fs::write(dir.join("prompts/model/coder.md"), "MODEL-ADAPTER-coder[dirty]\n").unwrap();
        Checkout { dir, c1, c2 }
    }
}

// ---- reading what a render wrote --------------------------------------------------------------

/// The directory of an item's bundle, given the line's directory.
pub fn bundle_dir(line_dir: &Path, item: &Item) -> PathBuf {
    line_dir.join(&item.bundle)
}

pub fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("{}/{rel}: {e}", dir.display()))
}

pub fn json(dir: &Path, rel: &str) -> serde_json::Value {
    serde_json::from_str(&read(dir, rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Every regular file under `dir`, by path relative to it.
pub fn files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// The layers an item's bundle holds, as its pin must name them: each regular file under
/// `nodes/` but `node.json` and `seat.json`, by path relative to `nodes/`, with the SHA-256 of
/// its bytes.
pub fn expected_layers(bundle: &Path) -> BTreeMap<String, String> {
    let nodes = bundle.join("nodes");
    files(&nodes)
        .into_iter()
        .filter(|f| !(f.ends_with("/node.json") || f.ends_with("/seat.json")))
        .map(|f| {
            let h = sha256_hex(&fs::read(nodes.join(&f)).unwrap());
            (f, h)
        })
        .collect()
}

/// An item's pin names exactly the bundle's layers, with the right hashes, and the commit.
pub fn assert_pin(line_dir: &Path, item: &Item, commit: &str) {
    assert_eq!(item.pin.commit, commit, "the pin names the commit the item was rendered from");
    let want = expected_layers(&bundle_dir(line_dir, item));
    assert!(!want.is_empty(), "the bundle holds layers");
    assert_eq!(item.pin.layers, want, "the pin holds each layer of the bundle, hashed as sha256_hex of its bytes");
}

// ---- the world for the binary -----------------------------------------------------------------

/// B-78's world (fake `gh`, the data repo, `$AF_HOME`, a home with the git config), with a
/// checkout to run the controller in.
pub struct Cli {
    pub w: World,
    pub checkout: Checkout,
}

pub fn cli(name: &str) -> Cli {
    let w = World::new(name, &rigs_toml("one"));
    let checkout = Checkout::new(&w.root);
    Cli { w, checkout }
}

impl Cli {
    pub fn home(&self) -> &Path {
        &self.w.af
    }

    pub fn line_dir(&self, l: &str) -> PathBuf {
        self.w.af.join("lines").join(l)
    }

    pub fn reader(&self, l: &str) -> LineReader {
        LineReader::open(&self.line_dir(l)).unwrap()
    }

    /// An open issue of hasami's for day 5 `part`, number `n`, with `labels`, whose text has intake's
    /// input link.
    pub fn issue(&mut self, n: u64, part: u8, labels: &str) {
        let body = PuzzleIssue {
            day: 5,
            part,
            input: "2026/day-05/input.txt".into(),
            url: "https://adventofcode.com/2026/day/5".into(),
            text: TEXT.into(),
        }
        .render();
        self.w.add_issue(DATA, n, HASAMI, "OPEN", labels, &format!("Day 5, part {part}"), &body);
    }

    pub fn live(&mut self, n: u64, part: u8) {
        self.issue(n, part, &format!("puzzle day-05 part-{part}"));
    }

    pub fn rerun(&mut self, n: u64, part: u8, rigs: &[&str]) {
        self.issue(n, part, &b78::rerun_labels(part, rigs));
    }

    /// Runs the controller with `args` in the checkout, with the fake `gh` first on `PATH`.
    pub fn run(&self, args: &[&str]) -> Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        Command::new(env!("CARGO_BIN_EXE_controller"))
            .args(args)
            .current_dir(&self.checkout.dir)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.w.fake.join("bin").display()))
            .env("HOME", &self.w.home)
            .env("AF_HOME", &self.w.af)
            .stdin(Stdio::null())
            .output()
            .expect("the controller binary starts")
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "controller {args:?} failed: {:?}\nstdout: {}\nstderr: {}",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    pub fn fails(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(!o.status.success(), "controller {args:?} should fail; stdout: {}", String::from_utf8_lossy(&o.stdout));
        String::from_utf8_lossy(&o.stderr).into_owned()
    }

    /// Every file under `$AF_HOME` and its bytes, for a before and after.
    pub fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.w.af).into_iter().map(|f| (fs::read(self.w.af.join(&f)).unwrap(), f)).map(|(b, f)| (f, b)).collect()
    }
}

/// The paths whose bytes differ between two snapshots, or that exist in one only.
pub fn changed(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut out: Vec<String> = after.iter().filter(|(k, v)| before.get(*k) != Some(v)).map(|(k, _)| k.clone()).collect();
    out.extend(before.keys().filter(|k| !after.contains_key(*k)).cloned());
    out.sort();
    out
}
