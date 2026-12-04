//! The AoC client, on hasami only (docs/plan.md#aoc-client).
//!
//! It fetches the puzzle page and the input and submits an answer. Every
//! request goes through the [`Fetch`] trait, a Strategy: [`Curl`] sends it
//! through hasami's `curl` with the cookie on stdin, and the tests swap in
//! synthetic pages. The client fails closed: [`classify`] maps a response
//! page to one [`Verdict`], and any page it cannot classify is an error that
//! stops the line.

mod classify;
mod curl;

pub use classify::{Verdict, classify};
pub use curl::{Curl, CurlInvocation, curl_invocation};

const BASE: &str = "https://adventofcode.com/2026";
const MAX_ANSWER_LEN: usize = 64;

/// Errors from the client. Every one of them stops the line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the AoC session is logged out")]
    LoggedOut,
    #[error("transport failed: {0}")]
    Transport(String),
    #[error("AoC answered with HTTP status {0}")]
    Status(u16),
    #[error("the response page could not be classified: {0}")]
    Unclassified(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One HTTP request to AoC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub user_agent: String,
    /// The full `Cookie` header value, `session=<token>`.
    pub cookie: String,
    /// Form fields for a POST; empty for a GET.
    pub form: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

/// The seam between the client and the network.
pub trait Fetch {
    fn send(&self, request: &Request) -> Result<Response, Error>;
}

/// The result of a submission: the verdict and the full page for the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub verdict: Verdict,
    pub page: String,
}

pub struct Client<F: Fetch> {
    fetch: F,
    cookie: String,
    user_agent: String,
}

impl<F: Fetch> Client<F> {
    pub fn new(fetch: F, session: &str, user_agent: &str) -> Self {
        Client {
            fetch,
            cookie: format!("session={session}"),
            user_agent: user_agent.to_string(),
        }
    }

    /// Fetches the day's puzzle page.
    pub fn fetch_puzzle(&self, day: u8) -> Result<String, Error> {
        check_day(day)?;
        self.get(format!("{BASE}/day/{day}"))
    }

    /// Fetches the day's input, verbatim.
    pub fn fetch_input(&self, day: u8) -> Result<String, Error> {
        check_day(day)?;
        self.get(format!("{BASE}/day/{day}/input"))
    }

    /// Submits an answer and classifies the response page.
    pub fn submit(&self, day: u8, level: u8, answer: &str) -> Result<Submission, Error> {
        check_day(day)?;
        check_level(level)?;
        check_answer(answer)?;
        let request = self.request(
            Method::Post,
            format!("{BASE}/day/{day}/answer"),
            vec![
                ("level".to_string(), level.to_string()),
                ("answer".to_string(), answer.to_string()),
            ],
        );
        let body = self.send(&request)?;
        let verdict = classify(&body)?;
        Ok(Submission {
            verdict,
            page: body,
        })
    }

    fn get(&self, url: String) -> Result<String, Error> {
        let request = self.request(Method::Get, url, Vec::new());
        self.send(&request)
    }

    fn request(&self, method: Method, url: String, form: Vec<(String, String)>) -> Request {
        Request {
            method,
            url,
            user_agent: self.user_agent.clone(),
            cookie: self.cookie.clone(),
            form,
        }
    }

    /// Sends a request and returns the body of a 200 response. A logged-out
    /// page is `LoggedOut` whatever the status.
    fn send(&self, request: &Request) -> Result<String, Error> {
        let response = self.fetch.send(request)?;
        if classify::is_logged_out(&response.body) {
            return Err(Error::LoggedOut);
        }
        if response.status != 200 {
            return Err(Error::Status(response.status));
        }
        Ok(response.body)
    }
}

fn check_day(day: u8) -> Result<(), Error> {
    if (1..=25).contains(&day) {
        Ok(())
    } else {
        Err(Error::InvalidArgument(format!("day {day} is not 1 to 25")))
    }
}

fn check_level(level: u8) -> Result<(), Error> {
    if level == 1 || level == 2 {
        Ok(())
    } else {
        Err(Error::InvalidArgument(format!("level {level} is not 1 or 2")))
    }
}

fn check_answer(answer: &str) -> Result<(), Error> {
    let ok = !answer.is_empty()
        && answer.len() <= MAX_ANSWER_LEN
        && answer
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ',');
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidArgument(
            "answer must be 1 to 64 letters, digits, '-' or ','".to_string(),
        ))
    }
}
