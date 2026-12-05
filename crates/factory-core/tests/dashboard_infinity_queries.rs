//! Every Infinity query in the AoC Factory dashboard that reads a URL names its
//! method in `url_options`. Without it the plugin fails with "Cannot read
//! properties of undefined (reading 'method')" and the panel shows nothing.

use std::{fs, path::PathBuf};

use serde_json::Value;

fn dashboard() -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../grafana/aoc-factory.json");
    serde_json::from_str(&fs::read_to_string(&p).expect("grafana/aoc-factory.json")).expect("the dashboard is JSON")
}

fn infinity_url_queries(v: &Value, out: &mut Vec<Value>) {
    match v {
        Value::Object(m) => {
            let infinity = m.get("datasource").and_then(|d| d.get("type")).and_then(Value::as_str)
                == Some("yesoreyeram-infinity-datasource");
            if infinity && m.contains_key("refId") && m.get("source").and_then(Value::as_str) == Some("url") {
                out.push(v.clone());
            }
            for x in m.values() {
                infinity_url_queries(x, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                infinity_url_queries(x, out);
            }
        }
        _ => {}
    }
}

#[test]
fn every_infinity_url_query_names_its_method() {
    let mut queries = vec![];
    infinity_url_queries(&dashboard(), &mut queries);
    assert!(!queries.is_empty(), "the dashboard reads status.json through Infinity");
    for q in &queries {
        assert_eq!(q["url_options"]["method"], "GET", "query {} on {} names no url_options.method", q["refId"], q["url"]);
    }
}
