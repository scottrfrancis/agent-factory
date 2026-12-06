//! The helper's questions to mini's Prometheus, asked through `curl` over its HTTP API, and
//! the reading of its answers. Each question is a fixed instant query; the helper never builds
//! a query from what it reads.

use std::collections::BTreeMap;

use serde_json::Value;

/// Each key's spend, by `key`.
pub const SPEND: &str = "af_key_spend_usd";
/// Each key's budget, by `key`.
pub const BUDGET: &str = "af_key_budget_usd";
/// Each key's spend 15 minutes ago.
pub const SPEND_15M: &str = "af_key_spend_usd offset 15m";
/// Each key's spend 24 hours ago.
pub const SPEND_24H: &str = "af_key_spend_usd offset 24h";
/// The seats running, by `rig`.
pub const RUN: &str = "af_run_active";
/// How long each running seat has run, by `rig`.
pub const LIVE: &str = "af_live_seconds";
/// Each rig's wall-time quantiles, by `rig` and `quantile`.
pub const WALL: &str = "af_rig_wall_seconds";
/// Each backend's fewest waiting runs over 15 minutes, by `backend`.
pub const WAITING: &str = "min_over_time(af_backend_waiting[15m])";
/// Whether dev's line has been stopped for the whole of 10 minutes.
pub const STOPPED: &str = "min_over_time(af_line_stopped{host=\"dev\"}[10m])";
/// Each part's highest state code over 2 hours, by `item`.
pub const CODE_MAX: &str = "max_over_time(af_item_code{kind=\"part\"}[2h])";
/// The parts that existed 2 hours ago, by `item`.
pub const CODE_2H: &str = "af_item_code{kind=\"part\"} offset 2h";

/// Every question, asked on every run.
pub const QUERIES: [&str; 11] = [SPEND, BUDGET, SPEND_15M, SPEND_24H, RUN, LIVE, WALL, WAITING, STOPPED, CODE_MAX, CODE_2H];

/// How long one query may take, in seconds.
const TIMEOUT_SECONDS: &str = "20";

/// One sample of an instant vector: its labels and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub labels: BTreeMap<String, String>,
    pub value: f64,
}

impl Sample {
    /// The value of a label, if the sample has it.
    pub fn label(&self, name: &str) -> Option<&str> {
        self.labels.get(name).map(String::as_str)
    }
}

/// curl's arguments for one instant query to the Prometheus at `base`: a GET of
/// `/api/v1/query`, failing on an HTTP error status.
pub fn curl_args(base: &str, query: &str) -> Vec<String> {
    let url = format!("{}/api/v1/query", base.trim_end_matches('/'));
    ["--silent", "--show-error", "--fail", "--max-time", TIMEOUT_SECONDS, "--get", "--data-urlencode"]
        .into_iter()
        .map(String::from)
        .chain([format!("query={query}"), url])
        .collect()
}

/// Reads Prometheus's answer to an instant query. Anything but a successful vector is an
/// error. A sample whose labels are not strings or whose value is not a finite number is left
/// out.
pub fn parse_vector(body: &str) -> Result<Vec<Sample>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("not JSON: {e}"))?;
    if v["status"] != "success" {
        return Err(format!("status {}", v["status"]));
    }
    if v["data"]["resultType"] != "vector" {
        return Err(format!("result type {}", v["data"]["resultType"]));
    }
    let rows = v["data"]["result"].as_array().ok_or("no result list")?;
    Ok(rows.iter().filter_map(sample).collect())
}

fn sample(row: &Value) -> Option<Sample> {
    let labels = row["metric"]
        .as_object()?
        .iter()
        .map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect::<Option<BTreeMap<_, _>>>()?;
    let value: f64 = row["value"][1].as_str()?.parse().ok()?;
    value.is_finite().then_some(Sample { labels, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_a_get_with_the_query_url_encoded_and_fails_on_an_error_status() {
        let args = curl_args("http://prom.test:9090/", SPEND_15M);
        assert_eq!(
            args,
            [
                "--silent",
                "--show-error",
                "--fail",
                "--max-time",
                "20",
                "--get",
                "--data-urlencode",
                "query=af_key_spend_usd offset 15m",
                "http://prom.test:9090/api/v1/query"
            ]
        );
    }

    #[test]
    fn a_vector_reads_into_its_samples() {
        let body = r#"{"status":"success","data":{"resultType":"vector","result":[
            {"metric":{"key":"rig-a","instance":"10.0.0.1:9466"},"value":[1796558400,"8.5"]},
            {"metric":{},"value":[1796558400,"1"]}]}}"#;
        let s = parse_vector(body).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].label("key"), Some("rig-a"));
        assert_eq!(s[0].label("rig"), None);
        assert_eq!(s[0].value, 8.5);
        assert_eq!(s[1].value, 1.0);
    }

    #[test]
    fn a_sample_with_no_finite_value_or_a_label_that_is_not_text_is_left_out() {
        let body = r#"{"status":"success","data":{"resultType":"vector","result":[
            {"metric":{"key":"a"},"value":[1,"NaN"]},
            {"metric":{"key":"b"},"value":[1,"+Inf"]},
            {"metric":{"key":"c"},"value":[1,"x"]},
            {"metric":{"key":"d"},"value":[1,2]},
            {"metric":{"key":5},"value":[1,"2"]},
            {"metric":"key","value":[1,"2"]},
            {"metric":{"key":"e"},"value":[1,"3"]}]}}"#;
        let s = parse_vector(body).unwrap();
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].label("key"), Some("e"));
    }

    #[test]
    fn anything_but_a_successful_vector_is_an_error() {
        for body in [
            "",
            "<html>",
            r#"{"status":"error","errorType":"bad_data","error":"parse error"}"#,
            r#"{"status":"success","data":{"resultType":"scalar","result":[1,"2"]}}"#,
            r#"{"status":"success","data":{"resultType":"vector"}}"#,
        ] {
            assert!(parse_vector(body).is_err(), "{body}");
        }
        assert_eq!(parse_vector(r#"{"status":"success","data":{"resultType":"vector","result":[]}}"#), Ok(vec![]));
    }
}
