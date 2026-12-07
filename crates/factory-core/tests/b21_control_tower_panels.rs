//! Acceptance tests for B-21: the Control Tower's floor, swimlanes, item journeys and
//! where-the-time-went panels, after the mock-up (docs/plan.md#control-tower).
//! Standard library plus `serde_json`, reading `grafana/aoc-factory.json`,
//! `docs/control-tower-mockup.json` and `grafana/prometheus-scrape.yaml`.
//!
//! Panels are found by type and a word in the title (case-insensitive):
//!
//! | Panel | type | title has |
//! | --- | --- | --- |
//! | floor | `canvas` | `floor` |
//! | swimlanes | `state-timeline` | `swimlane` |
//! | busy bars | `bargauge` | `busy` |
//! | item journeys | `state-timeline` | `journey` |
//! | where the time went | `barchart` | `time went` |
//! | nights | `barchart` | `night` |
//!
//! Layout is checked as the mock-up's width, height and x for each panel, and the vertical
//! distances between them, since the real dashboard's rows may shift the whole block.
//! Prometheus panels use data source type `prometheus`; status.json panels use the Infinity
//! data source `af-status`, with `source` `url` (never the mock-up's `inline` data).
//!
//! * Floor: one `rectangle` element per station of the mock-up (17), named as the mock-up names
//!   it, text from field `<station>_label` and background colour from field `<station>_state`,
//!   where `<station>` is a fixed station of `factory_core::floor::STATIONS`, a rig of
//!   `config/rigs.toml` or a backend of `floor::BACKENDS`. Queries: one Infinity target per host
//!   (`http://192.168.4.5:9466/status.json` and `http://192.168.7.237:9466/status.json`), with
//!   `root_selector` `floor` and a column for every field the canvas reads.
//!   Model lines (the mock-up's `#38bdf8` connections) take their width from the field
//!   `<line>_tpm`, where `<line>` is the rig they leave or the backend they enter.
//! * Swimlanes: query `af_activity`, legend `{{component}}`, value mappings keyed by the
//!   activity code with the activity word as text.
//! * Item journeys: query `af_item_code`, legend `{{item}}`, mappings keyed by state code.
//! * Time went: Infinity, root selector `items`, seconds converted to minutes (unit `m`, and a
//!   transformation that divides by 60). Nights: Infinity, root selector `nights`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use factory_core::activity::ACTIVITIES;
use factory_core::floor::{BACKENDS, STATIONS};
use factory_core::status::STATES;
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(rel: &str) -> Value {
    let text = fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is JSON: {e}"))
}

fn flatten(v: &Value, out: &mut Vec<Value>) {
    if let Some(ps) = v["panels"].as_array() {
        for p in ps {
            out.push(p.clone());
            flatten(p, out);
        }
    }
}

fn panels(dash: &Value) -> Vec<Value> {
    let mut out = vec![];
    flatten(dash, &mut out);
    out
}

fn find(dash: &Value, ty: &str, word: &str) -> Value {
    let hits: Vec<Value> = panels(dash)
        .into_iter()
        .filter(|p| p["type"] == ty && p["title"].as_str().is_some_and(|t| t.to_lowercase().contains(word)))
        .collect();
    assert_eq!(hits.len(), 1, "exactly one {ty} panel titled for {word:?}, found {}", hits.len());
    hits.into_iter().next().unwrap()
}

fn real() -> Value {
    load("grafana/aoc-factory.json")
}

fn mock() -> Value {
    load("docs/control-tower-mockup.json")
}

const SPECS: &[(&str, &str)] = &[
    ("canvas", "floor"),
    ("state-timeline", "swimlane"),
    ("bargauge", "busy"),
    ("state-timeline", "journey"),
    ("barchart", "time went"),
    ("barchart", "night"),
];

fn exprs(p: &Value) -> Vec<String> {
    p["targets"].as_array().map(|ts| ts.iter().filter_map(|t| t["expr"].as_str().map(String::from)).collect()).unwrap_or_default()
}

fn mapping_options(p: &Value) -> serde_json::Map<String, Value> {
    let ms = p["fieldConfig"]["defaults"]["mappings"].as_array().expect("value mappings");
    let m = ms.iter().find(|m| m["type"] == "value").expect("a value mapping");
    m["options"].as_object().expect("mapping options").clone()
}

fn color_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_lowercase()
}

fn is_prom(p: &Value) -> bool {
    p["datasource"]["type"] == "prometheus"
}

fn is_infinity(p: &Value) -> bool {
    p["datasource"]["type"] == "yesoreyeram-infinity-datasource" && p["datasource"]["uid"] == "af-status"
}

fn all_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Object(m) => m.values().for_each(|x| all_strings(x, out)),
        Value::Array(a) => a.iter().for_each(|x| all_strings(x, out)),
        _ => {}
    }
}

fn hex_colours(p: &Value) -> HashSet<String> {
    let mut s = vec![];
    all_strings(p, &mut s);
    s.into_iter().filter(|x| x.starts_with('#')).map(|x| x.to_lowercase()).collect()
}

#[test]
fn the_six_panels_exist_with_the_mockups_size_column_and_spacing() {
    let (r, m) = (real(), mock());
    let mut ys_real = vec![];
    let mut ys_mock = vec![];
    for (ty, word) in SPECS {
        let (a, b) = (find(&r, ty, word), find(&m, ty, word));
        for k in ["x", "w", "h"] {
            assert_eq!(a["gridPos"][k], b["gridPos"][k], "{word}: gridPos.{k}");
        }
        ys_real.push(a["gridPos"]["y"].as_i64().unwrap());
        ys_mock.push(b["gridPos"]["y"].as_i64().unwrap());
        let title = a["title"].as_str().unwrap().to_lowercase();
        assert!(!title.contains("simulated"), "{title}");
    }
    let rel = |v: &[i64]| v.iter().map(|y| y - v[0]).collect::<Vec<_>>();
    assert_eq!(rel(&ys_real), rel(&ys_mock), "vertical spacing follows the mock-up");
    assert!(!fs::read_to_string(root().join("grafana/aoc-factory.json")).unwrap().to_lowercase().contains("simulated"));
}

#[test]
fn no_new_panel_carries_inline_mock_data() {
    let r = real();
    for (ty, word) in SPECS {
        let p = find(&r, ty, word);
        let ts = p["targets"].as_array().expect("targets");
        assert!(!ts.is_empty(), "{word} has queries");
        for t in ts {
            assert_ne!(t["source"], "inline", "{word}: inline data");
            assert!(t.get("data").is_none_or(|d| d.is_null() || d == ""), "{word}: embedded data");
        }
        assert!(is_prom(&p) || is_infinity(&p), "{word}: data source");
    }
}

fn rig_names() -> Vec<String> {
    let t: toml::Value = fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap().parse().unwrap();
    t["rigs"].as_table().unwrap().keys().cloned().collect()
}

#[test]
fn the_floor_draws_every_station_from_the_floor_objects_of_both_hosts() {
    let (r, m) = (real(), mock());
    let p = find(&r, "canvas", "floor");
    let mp = find(&m, "canvas", "floor");
    assert!(is_infinity(&p));
    let urls: HashSet<String> = p["targets"].as_array().unwrap().iter().map(|t| t["url"].as_str().unwrap_or("").to_string()).collect();
    for u in ["http://192.168.4.5:9466/status.json", "http://192.168.7.237:9466/status.json"] {
        assert!(urls.contains(u), "no query for {u}");
    }
    let mut selectors = HashSet::new();
    for t in p["targets"].as_array().unwrap() {
        assert_eq!(t["root_selector"], "floor", "each host's floor object");
        for c in t["columns"].as_array().expect("columns") {
            selectors.insert(c["selector"].as_str().unwrap().to_string());
        }
    }
    let mut known: HashSet<String> = STATIONS.iter().map(|s| s.to_string()).collect();
    known.extend(BACKENDS.iter().map(|s| s.to_string()));
    known.extend(rig_names());

    let els = p["options"]["root"]["elements"].as_array().expect("canvas elements");
    let mels = mp["options"]["root"]["elements"].as_array().unwrap();
    let rects = |es: &Vec<Value>| -> Vec<String> {
        es.iter().filter(|e| e["type"] == "rectangle").map(|e| e["name"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(rects(els).len(), STATIONS.len() + BACKENDS.len() + rig_names().len(), "a box per station, backend and rig");
    assert_eq!(rects(els), rects(mels), "a box per station, named and ordered as in the mock-up");
    for e in els.iter().filter(|e| e["type"] == "rectangle") {
        let label = e["config"]["text"]["field"].as_str().expect("label field");
        let state = e["background"]["color"]["field"].as_str().expect("state field");
        let station = label.strip_suffix("_label").unwrap_or_else(|| panic!("{label}"));
        assert_eq!(state, format!("{station}_state"));
        assert!(known.contains(station), "{station} is not a station, rig or backend");
        assert!(selectors.contains(label) && selectors.contains(state), "{station}: no column in a query");
        assert_eq!(e["background"]["color"]["fixed"], "#4b5563");
        let mock_e = mels.iter().find(|x| x["name"] == e["name"]).unwrap();
        assert_eq!(e["placement"], mock_e["placement"], "{}: position", e["name"]);
    }
    let stations: HashSet<String> = els
        .iter()
        .filter(|e| e["type"] == "rectangle")
        .map(|e| e["config"]["text"]["field"].as_str().unwrap().trim_end_matches("_label").to_string())
        .collect();
    for s in STATIONS.iter().chain(BACKENDS.iter()) {
        assert!(stations.contains(*s), "station {s} missing from the floor");
    }
    for rg in rig_names() {
        assert!(stations.contains(&rg), "rig {rg} missing from the floor");
    }
}

#[test]
fn the_floor_colours_states_and_draws_lines_like_the_mockup() {
    let (r, m) = (real(), mock());
    let p = find(&r, "canvas", "floor");
    let mp = find(&m, "canvas", "floor");
    assert_eq!(p["fieldConfig"]["defaults"]["mappings"], mp["fieldConfig"]["defaults"]["mappings"], "state colours 0 to 4");
    let els = p["options"]["root"]["elements"].as_array().unwrap();
    let conns: Vec<(String, Value)> = els
        .iter()
        .flat_map(|e| e["connections"].as_array().cloned().unwrap_or_default().into_iter().map(move |c| (e["name"].as_str().unwrap().to_string(), c)))
        .collect();
    let mconns = mp["options"]["root"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["connections"].as_array().map(|c| c.len()).unwrap_or(0))
        .sum::<usize>();
    assert_eq!(conns.len(), mconns, "a line per path");
    let red: Vec<_> = conns.iter().filter(|(_, c)| color_of(&c["color"]["fixed"]) == "#ef4444").collect();
    assert_eq!(red.len(), 1, "one rejection line");
    assert_eq!(red[0].0, "Gate");
    assert_eq!(red[0].1["targetName"], "Controller");
    let model: Vec<_> = conns.iter().filter(|(_, c)| color_of(&c["color"]["fixed"]) == "#38bdf8").collect();
    assert_eq!(model.len(), rig_names().len() + BACKENDS.len(), "a line per rig and per backend");
    let rig_boxes: HashSet<String> = rig_names().into_iter().collect();
    for (src, c) in model {
        let field = c["size"]["field"].as_str().unwrap_or_else(|| panic!("{src}: model line width has no field"));
        let line = field.strip_suffix("_tpm").expect("a _tpm field");
        let name_of = |box_name: &str| -> String {
            let e = els.iter().find(|e| e["name"] == box_name).unwrap();
            e["config"]["text"]["field"].as_str().unwrap().trim_end_matches("_label").to_string()
        };
        let source = name_of(src);
        let target = name_of(c["targetName"].as_str().unwrap());
        if rig_boxes.contains(&source) {
            assert_eq!(line, source, "a rig's line is as wide as that rig's tokens per minute");
        } else {
            assert_eq!(line, target, "a backend's line is as wide as that backend's tokens per minute");
            assert!(BACKENDS.contains(&line));
        }
    }
    for (_, c) in conns.iter().filter(|(_, c)| !matches!(color_of(&c["color"]["fixed"]).as_str(), "#38bdf8" | "#ef4444")) {
        assert_eq!(color_of(&c["color"]["fixed"]), "#94a3b8");
    }
}

fn mapping_words(p: &Value) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> =
        mapping_options(p).iter().map(|(k, o)| (k.clone(), o["text"].as_str().unwrap_or("").to_string())).collect();
    v.sort_by_key(|(k, _)| k.parse::<u32>().unwrap_or(999));
    v
}

#[test]
fn the_swimlanes_draw_af_activity_with_the_activity_tables_mappings() {
    let r = real();
    let p = find(&r, "state-timeline", "swimlane");
    assert!(is_prom(&p));
    let e = exprs(&p);
    assert!(e.iter().any(|x| x.contains("af_activity")), "{e:?}");
    let ts = p["targets"].as_array().unwrap();
    assert!(ts.iter().any(|t| t["legendFormat"] == "{{component}}"), "one lane per component");
    let want: Vec<(String, String)> = ACTIVITIES.iter().map(|(c, w)| (c.to_string(), w.to_string())).collect();
    assert_eq!(mapping_words(&p), want, "value mappings follow the activity table");
    let opts = mapping_options(&p);
    let mock_opts = mapping_options(&find(&mock(), "state-timeline", "swimlane"));
    for (code, word) in ACTIVITIES {
        let c = color_of(&opts[&code.to_string()]["color"]);
        assert!(c.starts_with('#') && c.len() == 7, "{word}: a hex colour");
        if let Some(mo) = mock_opts.get(*word) {
            assert_eq!(c, color_of(&mo["color"]), "{word} keeps the mock-up's colour");
        }
    }
    assert_eq!(p["options"]["mergeValues"], true);
}

#[test]
fn the_item_journeys_draw_af_item_code_with_a_mapping_per_state() {
    let r = real();
    let p = find(&r, "state-timeline", "journey");
    assert!(is_prom(&p));
    assert!(exprs(&p).iter().any(|x| x.contains("af_item_code")));
    assert!(p["targets"].as_array().unwrap().iter().any(|t| t["legendFormat"].as_str().is_some_and(|l| l.contains("{{item}}"))));
    let want: Vec<(String, String)> = STATES.iter().enumerate().map(|(i, s)| (i.to_string(), s.to_string())).collect();
    assert_eq!(mapping_words(&p), want, "mappings follow the state list");
    let opts = mapping_options(&p);
    assert_eq!(color_of(&opts["7"]["color"]), "#facc15", "accepted");
    assert_eq!(color_of(&opts["8"]["color"]), "#dc2626", "rejected");
    let colours: HashSet<String> = opts.values().map(|o| color_of(&o["color"])).collect();
    assert_eq!(colours.len(), STATES.len(), "each state its own colour");
    assert_eq!(p["options"]["mergeValues"], true);
}

#[test]
fn the_busy_bars_share_the_last_hour_from_activity_backend_waiting_and_vllm() {
    let r = real();
    let p = find(&r, "bargauge", "busy");
    assert!(is_prom(&p));
    let e = exprs(&p);
    assert!(e.iter().any(|x| x.contains("af_activity")), "components");
    assert!(e.iter().any(|x| x.contains("af_backend_waiting")), "backends");
    assert!(e.iter().any(|x| x.contains("vllm:num_requests_running")), "devai-vllm");
    assert!(e.iter().any(|x| x.contains("1h")), "the last hour: {e:?}");
    let m = find(&mock(), "bargauge", "busy");
    let d = &p["fieldConfig"]["defaults"];
    let md = &m["fieldConfig"]["defaults"];
    assert_eq!(d["unit"], md["unit"]);
    assert_eq!(d["min"], md["min"]);
    assert_eq!(d["max"], md["max"]);
    assert_eq!(d["thresholds"], md["thresholds"], "green, amber at 80, red at 95");
    assert_eq!(p["options"]["orientation"], "horizontal");
}

fn columns(p: &Value) -> HashSet<String> {
    p["targets"].as_array().unwrap().iter().flat_map(|t| t["columns"].as_array().cloned().unwrap_or_default()).map(|c| c["selector"].as_str().unwrap().to_string()).collect()
}

#[test]
fn where_the_time_went_stacks_each_finished_items_minutes_by_stage() {
    let r = real();
    let p = find(&r, "barchart", "time went");
    assert!(is_infinity(&p));
    let t = &p["targets"][0];
    assert_eq!(t["url"], "http://192.168.4.5:9466/status.json", "items come from the controller");
    assert_eq!(t["root_selector"], "items");
    let cols = columns(&p);
    for c in ["item", "intake", "suite", "solve", "check", "gate", "submit", "waiting"] {
        assert!(cols.contains(c), "column {c}");
    }
    assert_eq!(p["options"]["stacking"], "normal");
    assert_eq!(p["fieldConfig"]["defaults"]["unit"], "m", "minutes");
    let mut tr = vec![];
    all_strings(&p["transformations"], &mut tr);
    assert!(tr.iter().any(|s| s.contains("60")), "seconds divided by 60: {tr:?}");
    let colours = hex_colours(&p["fieldConfig"]);
    for c in ["#7c3aed", "#16a34a", "#0891b2", "#9ca3af"] {
        assert!(colours.contains(c), "stage colour {c} from the mock-up");
    }
    let mx = find(&mock(), "barchart", "time went");
    assert_eq!(p["options"]["barWidth"], mx["options"]["barWidth"]);
}

#[test]
fn the_nights_chart_counts_accepted_parts_and_wrong_answers_from_the_gate() {
    let r = real();
    let p = find(&r, "barchart", "night");
    assert!(is_infinity(&p));
    let t = &p["targets"][0];
    assert_eq!(t["url"], "http://192.168.7.237:9466/status.json", "nights come from the gate");
    assert_eq!(t["root_selector"], "nights");
    let cols = columns(&p);
    for c in ["night", "accepted", "wrong_answers"] {
        assert!(cols.contains(c), "column {c}");
    }
    assert_eq!(p["options"]["stacking"], "none");
    let colours = hex_colours(&p["fieldConfig"]);
    assert!(colours.contains("#16a34a") && colours.contains("#dc2626"), "green accepted, red wrong: {colours:?}");
}

#[test]
fn the_dashboard_reads_only_the_three_vllm_metrics_that_no_factory_program_writes() {
    let r = real();
    let mut all = vec![];
    for p in panels(&r) {
        all.extend(exprs(&p));
    }
    let allowed = ["vllm:num_requests_running", "vllm:num_requests_waiting", "vllm:kv_cache_usage_perc"];
    let mut seen = HashSet::new();
    for e in &all {
        let mut rest = e.as_str();
        while let Some(i) = rest.find("vllm:") {
            let tail = &rest[i..];
            let end = tail.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':')).unwrap_or(tail.len());
            let tok = &tail[..end];
            assert!(allowed.contains(&tok), "{tok} is not one of the three");
            seen.insert(tok.to_string());
            rest = &tail[end..];
        }
    }
    assert!(seen.contains("vllm:num_requests_running"));
    for m in ["af_activity", "af_item_code", "af_backend_waiting"] {
        assert!(all.iter().any(|e| e.contains(m)), "no panel queries {m}");
    }
}

fn jobs(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('#') {
            continue;
        }
        if let Some(n) = l.strip_prefix("- job_name:") {
            out.push((n.trim().trim_matches('"').to_string(), vec![]));
        } else if let Some(j) = out.last_mut() {
            j.1.push(l.to_string());
        }
    }
    out
}

#[test]
fn the_scrape_file_records_the_af_status_job_and_the_vllm_job() {
    let text = fs::read_to_string(root().join("grafana/prometheus-scrape.yaml")).expect("scrape file");
    let js = jobs(&text);
    let names: Vec<&str> = js.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"af-status"), "{names:?}");
    assert!(names.contains(&"vllm"), "{names:?}");
    let vllm = &js.iter().find(|(n, _)| n == "vllm").unwrap().1;
    let body = vllm.join("\n");
    assert!(body.contains("metrics_path: /metrics"), "vLLM's own metrics page");
    assert!(body.contains("192.168.7.235:8000"), "dev-ai by IP address and vLLM's port: {body}");
    assert!(body.contains("scrape_interval: 15s"));
    assert!(!body.contains(".local"), "containers on mini cannot resolve .local names");
    let af = &js.iter().find(|(n, _)| n == "af-status").unwrap().1.join("\n");
    assert!(af.contains("192.168.4.5:9466") && af.contains("192.168.7.237:9466"), "af-status keeps both hosts");
}

#[test]
fn every_metric_family_the_dashboard_reads_has_a_scrape_job() {
    let r = real();
    let text = fs::read_to_string(root().join("grafana/prometheus-scrape.yaml")).unwrap();
    let names: Vec<String> = jobs(&text).into_iter().map(|(n, _)| n).collect();
    let mut all = String::new();
    for p in panels(&r) {
        for e in exprs(&p) {
            all.push_str(&e);
            all.push('\n');
        }
    }
    assert!(all.contains("af_") && names.iter().any(|n| n == "af-status"));
    assert!(all.contains("vllm:") && names.iter().any(|n| n == "vllm"));
}
