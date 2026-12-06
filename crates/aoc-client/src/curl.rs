//! Sends a request through hasami's `curl`. The cookie travels in a curl
//! config read from stdin (`--config -`), so it never appears in a command
//! line that `ps` could show.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::{Error, Fetch, Method, Request, Response};

/// The marker curl writes after the body, followed by the status code. It
/// holds no newline, so a log of curl's command line keeps it on one line.
const STATUS_MARKER: &str = "__aoc_client_status__:";
const TIMEOUT_SECONDS: &str = "30";

/// The arguments after the program name, and the text for curl's stdin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurlInvocation {
    pub args: Vec<String>,
    pub stdin: String,
}

/// Builds the curl invocation for a request. Redirects are not followed, so
/// a redirect is a bad status.
pub fn curl_invocation(request: &Request) -> CurlInvocation {
    let mut args: Vec<String> = [
        "--silent",
        "--show-error",
        "--max-time",
        TIMEOUT_SECONDS,
        "--config",
        "-",
        "--user-agent",
        &request.user_agent,
        "--write-out",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(format!("{STATUS_MARKER}%{{http_code}}"));
    if request.method == Method::Post {
        for (name, value) in &request.form {
            args.push("--data-urlencode".to_string());
            args.push(format!("{name}={value}"));
        }
    }
    args.push("--url".to_string());
    args.push(request.url.clone());
    let stdin = format!("cookie = \"{}\"\n", config_escape(&request.cookie));
    CurlInvocation { args, stdin }
}

fn config_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

/// The real [`Fetch`]: runs `curl` from `PATH`.
#[derive(Debug, Clone, Default)]
pub struct Curl;

impl Fetch for Curl {
    fn send(&self, request: &Request) -> Result<Response, Error> {
        let inv = curl_invocation(request);
        let mut child = Command::new("curl")
            .args(&inv.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Transport(format!("could not start curl: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(inv.stdin.as_bytes())
                .map_err(|e| Error::Transport(format!("could not write to curl: {e}")))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| Error::Transport(format!("curl failed: {e}")))?;
        if !output.status.success() {
            let code = output
                .status
                .code()
                .map_or("by a signal".to_string(), |c| c.to_string());
            return Err(Error::Transport(format!("curl exited {code}")));
        }
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| Error::Transport("curl output is not UTF-8".to_string()))?;
        parse_output(&stdout)
    }
}

fn parse_output(stdout: &str) -> Result<Response, Error> {
    let at = stdout
        .rfind(STATUS_MARKER)
        .ok_or_else(|| Error::Transport("curl output has no status".to_string()))?;
    let status = stdout[at + STATUS_MARKER.len()..]
        .trim()
        .parse::<u16>()
        .map_err(|_| Error::Transport("curl output has a bad status".to_string()))?;
    Ok(Response {
        status,
        body: stdout[..at].to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_splits_body_and_status() {
        let out = format!("a\nb\n{STATUS_MARKER}404");
        assert_eq!(
            parse_output(&out),
            Ok(Response {
                status: 404,
                body: "a\nb\n".to_string()
            })
        );
    }

    #[test]
    fn output_without_status_is_a_transport_error() {
        assert!(parse_output("body").is_err());
    }

    #[test]
    fn cookie_quotes_are_escaped() {
        assert_eq!(config_escape("a\"b\\c"), "a\\\"b\\\\c");
    }

    #[test]
    fn no_argument_holds_a_newline_or_an_escape_for_one() {
        let req = Request {
            method: Method::Post,
            url: "https://adventofcode.com/2026/day/7/answer".to_string(),
            user_agent: "ua".to_string(),
            cookie: "session=x".to_string(),
            form: vec![("level".to_string(), "1".to_string())],
        };
        let inv = curl_invocation(&req);
        // A shell's `echo` expands `\n`, so neither may reach a logged command line.
        assert!(inv.args.iter().all(|a| !a.contains('\n') && !a.contains('\\')), "{:?}", inv.args);
        assert!(inv.args.iter().any(|a| a == "__aoc_client_status__:%{http_code}"), "{:?}", inv.args);
    }

    #[test]
    fn a_newline_before_the_marker_stays_in_the_body() {
        let out = format!("<p>right</p>\n{STATUS_MARKER}200");
        assert_eq!(parse_output(&out), Ok(Response { status: 200, body: "<p>right</p>\n".to_string() }));
    }
}
