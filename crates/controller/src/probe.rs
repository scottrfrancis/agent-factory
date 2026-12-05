//! The backend probes and key spend for the Control Tower (docs/plan.md#control-tower).
//!
//! On every pass the controller sends `GET /v1/models` to `studio-omlx`, reads vLLM's own
//! `/metrics` page on `devai-vllm`, sends `GET /api/version` to dev-ai's Ollama, `devai-ollama`, and reads each rig key's spend and budget from the proxy's
//! `/key/info`. Each call is `curl` with a three-second timeout, and a key goes in a header read
//! from stdin (`-H @-`), never on a command line. Nothing probes the Anthropic API, since every
//! call to it is billed.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

/// The model whose vLLM gauges go into `devai-vllm`'s floor label.
pub const VLLM_MODEL: &str = "workhorse";
/// The probe's timeout, in seconds.
pub const TIMEOUT_SECONDS: &str = "3";

/// vLLM's three gauges for the `workhorse` model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VllmStats {
    pub running: u64,
    pub waiting: u64,
    pub kv_cache_usage: f64,
}

/// What a probe got: the HTTP status and the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub status: u16,
    pub body: String,
}

impl Probe {
    /// The server answered 200.
    pub fn up(&self) -> bool {
        self.status == 200
    }
}

/// Reads `vllm:num_requests_running`, `vllm:num_requests_waiting` and `vllm:kv_cache_usage_perc`
/// for the `workhorse` model from vLLM's metrics page; `None` unless all three are there.
pub fn parse_vllm_metrics(text: &str) -> Option<VllmStats> {
    let (mut running, mut waiting, mut cache) = (None, None, None);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let Some((head, value)) = line.rsplit_once(' ') else { continue };
        let Some((name, labels)) = head.split_once('{') else { continue };
        let Some(labels) = labels.strip_suffix('}') else { continue };
        let model = labels
            .split(',')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| k.trim() == "model_name")
            .map(|(_, v)| v.trim().trim_matches('"'));
        if model != Some(VLLM_MODEL) {
            continue;
        }
        let Ok(v) = value.parse::<f64>() else { continue };
        if !v.is_finite() || v < 0.0 {
            continue;
        }
        match name {
            "vllm:num_requests_running" => running = Some(v as u64),
            "vllm:num_requests_waiting" => waiting = Some(v as u64),
            "vllm:kv_cache_usage_perc" => cache = Some(v),
            _ => {}
        }
    }
    Some(VllmStats { running: running?, waiting: waiting?, kv_cache_usage: cache? })
}

/// Reads `(spend, max_budget)` from the proxy's `/key/info` answer.
pub fn parse_key_info(json: &str) -> Option<(f64, f64)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let info = v.get("info")?;
    let spend = info.get("spend")?.as_f64()?;
    let budget = info.get("max_budget")?.as_f64()?;
    (spend.is_finite() && budget.is_finite() && spend >= 0.0 && budget >= 0.0).then_some((spend, budget))
}

/// The `curl` arguments, program excluded, for a probe of `url`: a three-second timeout, the
/// headers read from stdin, the status code on the last line of the output, and the url last.
pub fn curl_args(url: &str) -> Vec<String> {
    ["--silent", "--show-error", "--max-time", TIMEOUT_SECONDS, "-H", "@-", "--write-out", "\n%{http_code}", url]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Splits curl's output into the body and the status code that `--write-out` put last.
pub fn split_output(out: &str) -> Option<Probe> {
    let (body, code) = out.rsplit_once('\n')?;
    Some(Probe { status: code.trim().parse().ok()?, body: body.to_string() })
}

/// Runs a probe of `url` with `headers` (such as `Authorization: Bearer <key>`) on curl's stdin.
/// `None` when curl fails: a refused connection, a timeout or no curl at all.
pub fn probe(url: &str, headers: &[String]) -> Option<Probe> {
    let mut child = Command::new("curl")
        .args(curl_args(url))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let text: String = headers.iter().map(|h| format!("{h}\n")).collect();
    let _ = stdin.write_all(text.as_bytes());
    drop(stdin);
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    split_output(&String::from_utf8_lossy(&out.stdout))
}

/// `GET /v1/models` on an OpenAI-style base url such as `http://host:8080/v1`.
pub fn models_url(base: &str) -> String {
    let base = base.trim_end_matches('/');
    if base.ends_with("/v1") { format!("{base}/models") } else { format!("{base}/v1/models") }
}

/// vLLM's own metrics page, `/metrics` at the server's root, from its OpenAI-style base url.
pub fn vllm_metrics_url(base: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{}/metrics", base.strip_suffix("/v1").unwrap_or(base))
}

/// Ollama's version endpoint, `/api/version` at the server's root, from its address with or
/// without the OpenAI-style `/v1`.
pub fn ollama_version_url(base: &str) -> String {
    let base = base.trim_end_matches('/');
    let root = base.strip_suffix("/v1").unwrap_or(base).trim_end_matches('/');
    format!("{root}/api/version")
}

/// The header that carries a key.
pub fn bearer(key: &str) -> String {
    format!("Authorization: Bearer {key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_code_comes_from_the_last_line() {
        assert_eq!(split_output("{\"data\":[]}\n200"), Some(Probe { status: 200, body: "{\"data\":[]}".into() }));
        assert_eq!(split_output("\n000"), Some(Probe { status: 0, body: String::new() }));
        assert!(!split_output("x\n503").unwrap().up());
        assert_eq!(split_output("no code"), None);
    }

    #[test]
    fn urls_come_from_the_base_url() {
        assert_eq!(models_url("http://192.168.4.7:8080/v1"), "http://192.168.4.7:8080/v1/models");
        assert_eq!(models_url("http://h:1/"), "http://h:1/v1/models");
        assert_eq!(vllm_metrics_url("http://192.168.7.235:8000/v1/"), "http://192.168.7.235:8000/metrics");
    }

    #[test]
    fn a_page_missing_a_gauge_gives_nothing() {
        let text = "vllm:num_requests_running{model_name=\"workhorse\"} 1\nvllm:num_requests_waiting{model_name=\"workhorse\"} 0\n";
        assert_eq!(parse_vllm_metrics(text), None);
    }

    #[test]
    fn a_refused_probe_is_none() {
        // Port 9 on localhost has no server; curl fails, or is missing, and either way the
        // probe reports nothing rather than an error.
        assert_eq!(probe("http://127.0.0.1:9/v1/models", &[bearer("sk-test")]), None);
    }
}
