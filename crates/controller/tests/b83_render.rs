//! Acceptance tests for B-83's rendering (docs/line-backlogs.md 2.2 and section 5): the controller
//! renders an item from a commit of the factory checkout, resolving the graph and hashing the
//! layers, so the runner reads nothing else. Function-level tests; the subcommands that call it
//! are in b83_subcommands.rs.
//!
//! API assumed, in the `controller` crate, module `render` (the solver may re-export at the root):
//!
//! * `IssueFacts { number: u64, year: u16, day: u8, part: u8, mode: String, text: String,
//!   input: Vec<u8>, feedback: String, run: u32, round: u32, after: String, start: String }`: what
//!   the item needs of its issue. `text` is the issue's puzzle text as intake wrote it, with its
//!   `Input:` link line; `mode` is `live`, `backfill`, `dry-run` or `rerun`.
//! * `RenderRequest<'a> { checkout: &'a Path, commit: &'a str, id: &'a str, facts: &'a IssueFacts,
//!   added_by: &'a str, added_at: &'a str }`.
//! * `render_item(line: &factory_core::line::Controller, req: &RenderRequest) -> Result<Item, String>`:
//!   renders item `req.id` of the line whose directory `line.dir()` is (the directory's name is
//!   the line's letter, and `req.id` starts with it) into `<line dir>/items/<id>/`, and returns
//!   the item. It does not append to the backlog: the caller adds the item. It reads every file
//!   from `req.commit` in the git repository `req.checkout` with `git show <commit>:<path>`
//!   (`config/rigs.toml`, `config/classes.toml`, `config/graphs/<name>.toml`, `prompts/...`), so
//!   the checkout's working tree and HEAD do not matter. `req.commit` is anything `git rev-parse`
//!   takes; the item's `pin.commit` is the full 40-hex id.
//!   The line `L` is the rig `rig-<l>` of the commit's `rigs.toml`; a line with no rig is an error.
//!   On any error nothing is left under `items/`.
//!
//! # Decisions
//!
//! * A graph line (a rig with `graph = "b"`) is rendered in full: one `nodes/<id>/` for every
//!   node of the graph, each as a dev node on the line's key, and the graph file's bytes as
//!   `<bundle>/graph.toml` (outside `nodes/`, so not a layer: the runner of B-85 walks the edges
//!   from it). B-83 does not refuse graph lines.
//! * `item.bundle` is `items/<id>` (relative to the line's directory) or the absolute path of it.
//! * `item.limits` are the rig's `wall_seconds` and `tokens` in the commit's `rigs.toml`.
//! * A dev node (B-82's layout):
//!   - `node.json`: `placement` "dev", `harness`, `model`, `provider`, `image` (the class's),
//!     `network` "af-rigs", `proxy_base_url` "http://litellm:4000", `key_env` (the rig's key,
//!     `LITELLM_KEY_RIG_D` for rig-d) and `flags` (`prompts::harness_flags` for `/layers/append-system-prompt.md`).
//!   - `prompt.md` is the node's user template filled with the item's year, day, part and
//!     `feedback`: `user/<harness>.md` for a one-session rig, `user/<harness>-<op>.md` for a graph node.
//!   - `work/AGENTS.md` and `work/CLAUDE.md` hold the node's recipe: `recipe/plan.md` then
//!     `recipe/build.md` for a one-session rig, `recipe/<op>.md` for a graph node.
//!   - `layers/append-system-prompt.md` holds the harness adapter then the model adapter, for a
//!     Claude Code node only (the other harnesses take them in `flags`).
//! * A laptop node (rig on host `bladerunner`) has `node.json` with `placement` "laptop",
//!   `harness`, `model`, `provider` and no `image`, `key_env`, `network` or `proxy_base_url`; a
//!   `seat.json` that `controller::remote::SeatFile::parse` reads (run name valid, the model, its
//!   thinking from `[omp]`, `wall_seconds` from the item's limits, `server` and `omp` tables, and
//!   `plan` from `[plan]` for a two-unit rig); `prompt.md` (the build unit's, for a two-unit
//!   rig); `layers/append-system-prompt.md` with the adapters; and for a two-unit rig
//!   `layers/AGENTS.md` and `layers/CLAUDE.md` (the build recipe), `plan/prompt.md`,
//!   `plan/layers/AGENTS.md` and `plan/layers/CLAUDE.md` (the plan recipe) and
//!   `plan/layers/append-system-prompt.md`. A one-unit laptop rig keeps its recipe as `work/AGENTS.md`
//!   and `work/CLAUDE.md`, as its seat does today.
//! * `puzzle/puzzle.md` is the issue's text as a seat reads it (B-73: the `Input:` link line
//!   replaced) and `puzzle/input.txt` the input's bytes.
//! * The pin names every regular file under `nodes/` except `node.json` and `seat.json`, by its
//!   path relative to `nodes/`, with `prompts::sha256_hex` of its bytes, and nothing else.

mod b83_common;

use std::fs;
use std::path::Path;

use b83_common::*;
use controller::render::{IssueFacts, RenderRequest, render_item};
use controller::remote::SeatFile;
use factory_core::line::{Controller, Item};

fn facts(part: u8, feedback: &str) -> IssueFacts {
    IssueFacts {
        number: 301,
        year: 2026,
        day: 5,
        part,
        mode: "rerun".into(),
        text: TEXT.into(),
        input: INPUT.as_bytes().to_vec(),
        feedback: feedback.into(),
        run: 1,
        round: 0,
        after: String::new(),
        start: "empty".into(),
    }
}

struct Rendered {
    line_dir: std::path::PathBuf,
    item: Item,
    bundle: std::path::PathBuf,
}

fn render(co: &Checkout, home: &Path, commit: &str, id: &str, f: &IssueFacts) -> Result<Rendered, String> {
    let letter = id.split('-').next().unwrap();
    let line_dir = home.join("lines").join(letter);
    let line = Controller::open(&line_dir).unwrap();
    let req = RenderRequest { checkout: &co.dir, commit, id, facts: f, added_by: "test", added_at: "2026-12-11T10:00:00Z" };
    let item = render_item(&line, &req)?;
    let bundle = bundle_dir(&line_dir, &item);
    Ok(Rendered { line_dir, item, bundle })
}

fn world(name: &str) -> (std::path::PathBuf, Checkout) {
    let root = temp_dir(name);
    let co = Checkout::new(&root);
    (root.join("af"), co)
}

#[test]
fn an_item_is_rendered_from_a_commit_other_than_the_checkouts_with_that_commits_layers_and_hashes() {
    let (home, co) = world("other-commit");
    // HEAD is C2 and the working tree is dirty; the item is rendered from C1, by a short id.
    let r = render(&co, &home, &co.c1[..10], "D-0001", &facts(1, "FB-ONE")).unwrap();
    let node = r.bundle.join("nodes/D1");
    let recipe_one = format!("{}{}", recipe("one", "plan"), recipe("one", "build"));
    assert_eq!(read(&node, "work/AGENTS.md"), recipe_one);
    assert_eq!(read(&node, "work/CLAUDE.md"), recipe_one);
    assert_eq!(
        read(&node, "layers/append-system-prompt.md"),
        format!("{}{}", harness_adapter("one", "claude-code"), model_adapter("one", "coder"))
    );
    assert_eq!(read(&node, "prompt.md"), filled(&whole_template("one", "claude-code"), 1, "FB-ONE"));
    let flags: Vec<String> = serde_json::from_value(json(&node, "node.json")["flags"].clone()).unwrap();
    assert_eq!(flags, ["--append-system-prompt-file", "/layers/append-system-prompt.md", "--effort", "high"]);
    assert_eq!(r.item.limits.wall_seconds, 2700);
    assert_pin(&r.line_dir, &r.item, &co.c1);
    assert_eq!(r.item.pin.commit.len(), 40, "the full id, not the short one asked for");
    for f in files(&r.bundle) {
        let text = read(&r.bundle, &f);
        assert!(!text.contains("[two]") && !text.contains("[dirty]"), "{f} holds a byte of another commit or the working tree");
    }

    // The same item from C2: that commit's layers, hashes, settings and limits.
    let two = render(&co, &home, &co.c2, "D-0002", &facts(1, "FB-ONE")).unwrap();
    let node2 = two.bundle.join("nodes/D1");
    let recipe_two = format!("{}{}", recipe("two", "plan"), recipe("two", "build"));
    assert_eq!(read(&node2, "work/AGENTS.md"), recipe_two, "C2's recipe, not the working tree's dirty plan.md");
    assert!(read(&node2, "layers/append-system-prompt.md").contains("MODEL-ADAPTER-coder[two]"), "C2's adapter, not the dirty one");
    let flags2: Vec<String> = serde_json::from_value(json(&node2, "node.json")["flags"].clone()).unwrap();
    assert_eq!(&flags2[2..], ["--effort", "low"]);
    assert_eq!(two.item.limits.wall_seconds, 1800);
    assert_pin(&two.line_dir, &two.item, &co.c2);
    assert_ne!(two.item.pin.layers["D1/work/AGENTS.md"], r.item.pin.layers["D1/work/AGENTS.md"]);
    assert_ne!(two.item.pin.commit, r.item.pin.commit);
}

#[test]
fn a_one_session_dev_node_is_the_seat_todays_pass_would_build() {
    let (home, co) = world("dev-node");
    let r = render(&co, &home, &co.c1, "D-0001", &facts(2, "")).unwrap();
    let node = r.bundle.join("nodes/D1");
    let spec = json(&node, "node.json");
    assert_eq!(spec["placement"], "dev");
    assert_eq!(spec["harness"], "claude-code");
    assert_eq!(spec["model"], "coder");
    assert_eq!(spec["provider"], "litellm");
    assert_eq!(spec["image"], "af-puzzle:stage0");
    assert_eq!(spec["network"], NETWORK);
    assert_eq!(spec["proxy_base_url"], PROXY);
    assert_eq!(spec["key_env"], "LITELLM_KEY_RIG_D");
    assert_eq!(read(&node, "prompt.md"), filled(&whole_template("one", "claude-code"), 2, ""));
    assert_eq!(files(&r.bundle.join("nodes")).len(), 5, "node.json, prompt.md, the adapters and two recipe files, and nothing else");
    assert_eq!(fs::read_dir(r.bundle.join("nodes")).unwrap().count(), 1, "one node");
}

#[test]
fn the_puzzle_is_the_cleaned_text_and_the_input() {
    let (home, co) = world("puzzle");
    let r = render(&co, &home, &co.c1, "D-0001", &facts(1, "")).unwrap();
    assert_eq!(read(&r.bundle, "puzzle/puzzle.md"), CLEAN);
    assert!(!read(&r.bundle, "puzzle/puzzle.md").contains("https://"), "the link into the private repo is gone");
    assert_eq!(fs::read(r.bundle.join("puzzle/input.txt")).unwrap(), INPUT.as_bytes());
}

#[test]
fn the_item_carries_its_issue_and_where_it_came_from() {
    let (home, co) = world("fields");
    let mut f = facts(2, "the failing cases");
    (f.run, f.round, f.after, f.start, f.mode) = (3, 2, "D-0001".into(), "after".into(), "dry-run".into());
    let r = render(&co, &home, &co.c1, "D-0007", &f).unwrap();
    let i = &r.item;
    assert_eq!((i.id.as_str(), i.issue, i.year, i.day, i.part), ("D-0007", 301, 2026, 5, 2));
    assert_eq!((i.mode.as_str(), i.run, i.round), ("dry-run", 3, 2));
    assert_eq!((i.after.as_str(), i.start.as_str(), i.feedback.as_str()), ("D-0001", "after", "the failing cases"));
    assert_eq!((i.added_by.as_str(), i.added_at.as_str()), ("test", "2026-12-11T10:00:00Z"));
    assert_eq!(i.limits.tokens, 50_000_000);
    assert_eq!(r.bundle.canonicalize().unwrap(), r.line_dir.join("items/D-0007").canonicalize().unwrap());
    assert!(r.bundle.join("nodes/D1/node.json").is_file());
}

#[test]
fn a_graph_line_is_rendered_node_by_node() {
    let (home, co) = world("graph");
    let r = render(&co, &home, &co.c1, "B-0001", &facts(1, "FB")).unwrap();
    let mut nodes: Vec<String> = fs::read_dir(r.bundle.join("nodes")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    nodes.sort();
    assert_eq!(nodes, ["B1", "B2", "B3"]);
    assert_eq!(read(&r.bundle, "graph.toml"), graph_b("one"), "the graph's bytes from the commit, not the working tree");
    for (id, op, h, model, image) in [
        ("B1", "plan", "omp", "claude-opus-5-5", "af-puzzle:omp"),
        ("B2", "build", "omp", "claude-haiku-5-5", "af-puzzle:omp"),
        ("B3", "review", "codex", "kimi-k3", "af-puzzle:stage0"),
    ] {
        let node = r.bundle.join("nodes").join(id);
        let spec = json(&node, "node.json");
        assert_eq!((spec["placement"].as_str(), spec["harness"].as_str(), spec["model"].as_str()), (Some("dev"), Some(h), Some(model)), "{id}");
        assert_eq!((spec["provider"].as_str(), spec["image"].as_str()), (Some("litellm"), Some(image)), "{id}");
        assert_eq!(spec["key_env"], "LITELLM_KEY_RIG_B", "{id}: the line's key");
        assert_eq!(read(&node, "prompt.md"), filled(&node_template("one", h, op), 1, "FB"), "{id}: user/{h}-{op}.md");
        assert_eq!(read(&node, "work/AGENTS.md"), recipe("one", op), "{id}: the node's op's recipe");
        assert_eq!(read(&node, "work/CLAUDE.md"), recipe("one", op), "{id}");
        assert!(!node.join("layers").exists(), "{id}: omp and Codex take their adapters in flags");
        let flags = spec["flags"].as_array().unwrap();
        assert!(
            flags.iter().any(|f| f.as_str().is_some_and(|f| f.contains(&format!("HARNESS-ADAPTER-{h}[one]")))),
            "{id}: the harness adapter travels in the flags: {flags:?}"
        );
    }
    assert_pin(&r.line_dir, &r.item, &co.c1);
    assert_eq!(r.item.pin.layers.len(), 9, "three nodes of prompt.md and two recipe files");
}

#[test]
fn a_laptop_two_unit_seat_is_rendered_as_the_bundle_af_remote_takes() {
    let (home, co) = world("laptop");
    let r = render(&co, &home, &co.c1, "G-0001", &facts(1, "FB")).unwrap();
    let node = r.bundle.join("nodes/G1");
    let spec = json(&node, "node.json");
    assert_eq!(spec["placement"], "laptop");
    assert_eq!((spec["harness"].as_str(), spec["model"].as_str(), spec["provider"].as_str()), (Some("omp"), Some("qwen3.6-35b-a3b-mtp"), Some("llama")));
    for k in ["image", "key_env", "network", "proxy_base_url"] {
        assert!(spec.get(k).is_none(), "a laptop node has no {k}");
    }
    let seat = SeatFile::parse(&read(&node, "seat.json")).expect("seat.json is B-55's format");
    assert_eq!((seat.model.as_str(), seat.thinking.as_str(), seat.wall_seconds), ("qwen3.6-35b-a3b-mtp", "high", 2700));
    assert_eq!(seat.server, Some(serde_json::json!({ "image": "llama:test", "ctx": 65536 })));
    assert_eq!(seat.omp, Some(serde_json::json!({ "context_window": 65536, "max_tokens": 8192 })));
    let plan = seat.plan.expect("a two-unit rig's seat.json has its plan unit");
    assert_eq!((plan.thinking.as_str(), plan.wall_seconds), ("low", 900));

    let adapters = format!("{}{}", harness_adapter("one", "omp"), model_adapter("one", "qwen3.6-35b-a3b-mtp"));
    assert_eq!(read(&node, "prompt.md"), filled(&node_template("one", "omp", "build"), 1, "FB"), "the build unit's prompt");
    assert_eq!(read(&node, "plan/prompt.md"), filled(&node_template("one", "omp", "plan"), 1, "FB"));
    for f in ["layers/AGENTS.md", "layers/CLAUDE.md"] {
        assert_eq!(read(&node, f), recipe("one", "build"), "{f}");
    }
    for f in ["plan/layers/AGENTS.md", "plan/layers/CLAUDE.md"] {
        assert_eq!(read(&node, f), recipe("one", "plan"), "{f}");
    }
    assert_eq!(read(&node, "layers/append-system-prompt.md"), adapters);
    assert_eq!(read(&node, "plan/layers/append-system-prompt.md"), adapters, "the same bytes for both units");
    assert!(!node.join("work").exists(), "a two-unit seat keeps its recipes in its layers");
    assert_pin(&r.line_dir, &r.item, &co.c1);
    assert_eq!(read(&r.bundle, "puzzle/puzzle.md"), CLEAN);
}

#[test]
fn rendering_writes_only_the_items_bundle_and_adds_nothing_to_the_backlog() {
    let (home, co) = world("writes");
    let r = render(&co, &home, &co.c1, "D-0001", &facts(1, "")).unwrap();
    for f in files(&r.line_dir) {
        assert!(f.starts_with("items/D-0001/"), "rendering wrote {f}");
    }
    assert!(r.line_dir.join("items/D-0001").is_dir());
    assert!(!r.line_dir.join("backlog.jsonl").exists(), "the caller adds the item once its bundle is whole");
    assert!(!files(&r.line_dir).iter().any(|f| f.contains(".tmp")), "no temporary file is left");
}

#[test]
fn an_unknown_commit_is_an_error_that_writes_nothing() {
    let (home, co) = world("unknown-commit");
    let err = render(&co, &home, "0123456789abcdef0123456789abcdef01234567", "D-0001", &facts(1, "")).err().expect("an error");
    assert!(err.contains("0123456789abcdef"), "the error names the commit: {err}");
    let items = home.join("lines/D/items");
    assert!(!items.exists() || files(&items).is_empty(), "nothing was left under items/");
}

#[test]
fn a_layer_missing_at_the_commit_is_an_error_that_leaves_no_half_bundle() {
    let (home, co) = world("missing-layer");
    // A commit that lacks a layer the other commits have: a clone of the checkout without the
    // Claude Code user template.
    let clone = co.dir.parent().unwrap().join("gap");
    git(&co.dir, &["clone", "-q", &co.dir.display().to_string(), &clone.display().to_string()]);
    git(&clone, &["checkout", "-q", &co.c1]);
    git(&clone, &["rm", "-q", "prompts/user/claude-code.md"]);
    git(&clone, &["commit", "-q", "-m", "gap"]);
    let gap = git(&clone, &["rev-parse", "HEAD"]);
    let co = Checkout { dir: clone, c1: co.c1.clone(), c2: co.c2.clone() };
    let err = render(&co, &home, &gap, "D-0001", &facts(1, "")).err().expect("an error");
    assert!(err.contains("user/claude-code.md"), "the error names the missing layer: {err}");
    let items = home.join("lines/D/items");
    assert!(!items.exists() || files(&items).is_empty(), "no half-written bundle: {:?}", files(&items));
    // A line the commit has no rig for.
    let err = render(&co, &home, &co.c1, "X-0001", &facts(1, "")).err().expect("an error");
    assert!(err.contains("rig-x"), "{err}");
}
