//! Acceptance tests for B-04: the AoC client (docs/plan.md#aoc-client).
//! Standard library only (the crate may use what it likes).
//!
//! The pages below are synthetic, with AoC's HTML structure and invented
//! text (ADR-0007). The spec names no Rust items, so these tests fix the
//! public API of the `aoc-client` crate (library name `aoc_client`):
//!
//! * `aoc_client::Method`: `Get`, `Post`; derives `Debug`, `Clone`, `Copy`,
//!   `PartialEq`.
//! * `aoc_client::Request`, deriving `Debug`, `Clone`, `PartialEq`, with
//!   public fields `method: Method`, `url: String`, `user_agent: String`,
//!   `cookie: String` (the full `Cookie` header value, `session=<token>`) and
//!   `form: Vec<(String, String)>` (empty for a GET).
//! * `aoc_client::Response { pub status: u16, pub body: String }`, deriving
//!   `Debug`, `Clone`, `PartialEq`.
//! * `aoc_client::Fetch`: `fn send(&self, request: &Request) -> Result<Response, Error>`.
//!   This is the seam the tests replace.
//! * `aoc_client::Error`: derives `Debug`, `PartialEq`; has the variants
//!   `LoggedOut` and `Transport(String)`, and others the tests do not name.
//! * `aoc_client::Client::new(fetch: F, session: &str, user_agent: &str)`
//!   with `F: Fetch`, and the methods
//!   `fetch_puzzle(&self, day: u8) -> Result<String, Error>`,
//!   `fetch_input(&self, day: u8) -> Result<String, Error>` (body verbatim) and
//!   `submit(&self, day: u8, level: u8, answer: &str) -> Result<Submission, Error>`.
//! * `aoc_client::Submission { pub verdict: Verdict, pub page: String }`
//!   (the full response page is kept for the gate's record).
//! * `aoc_client::Verdict`: `Right`, `TooHigh`, `TooLow`, `Wrong`,
//!   `Wait { seconds: u64 }`, `WrongLevel`; derives `Debug`, `Clone`,
//!   `PartialEq`; `word(&self) -> &'static str` gives the one verdict word:
//!   `right`, `too-high`, `too-low`, `wrong`, `wait`, `wrong-level`.
//! * `aoc_client::classify(page: &str) -> Result<Verdict, Error>`. A page it
//!   cannot classify is an `Err` (the line stops); the logged-out page is
//!   `Err(Error::LoggedOut)`.
//! * `aoc_client::curl_invocation(request: &Request) -> CurlInvocation` with
//!   public fields `args: Vec<String>` (arguments after the program name) and
//!   `stdin: String`. The cookie goes in `stdin` and never in `args`.
//!
//! The client validates before it sends: day 1 to 25, level 1 or 2, and an
//! answer of 1 to 64 characters from letters, digits, `-` and `,`.

use std::sync::{Arc, Mutex};

use aoc_client::{
    Client, Error, Fetch, Method, Request, Response, Verdict, classify, curl_invocation,
};

const TOKEN: &str = "s3cr3t-token-0123456789abcdef";
const UA: &str = "agent-factory-aoc-client/0.1 (contact: author@example.invalid)";

// ---------- synthetic pages ----------

fn page(main: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en-us\">\n<head><title>Day 7 - Advent of Code 2026</title></head>\n\
         <body>\n<header><div><h1 class=\"title-global\"><a href=\"/\">Advent of Code</a></h1></div></header>\n\
         <div id=\"middle\">\n<main>\n{main}\n<p>[<a href=\"/2026/day/7\">Return to Day 7</a>]</p>\n</main>\n</div>\n</body>\n</html>\n"
    )
}

fn right() -> String {
    page("<article><p>That's the right answer!  You are one gold star closer to restoring the invented lighthouse. <a href=\"/2026/day/7#part2\">[Continue to Part Two]</a></p></article>")
}
fn too_high() -> String {
    page("<article><p>That's not the right answer; your answer is <span>too high</span>.  If you're stuck, make sure you're using the full input data. [<a href=\"/2026/day/7\">Return</a>]</p></article>")
}
fn too_low() -> String {
    page("<article><p>That's not the right answer; your answer is too low.  Curse the invented gnomes. </p></article>")
}
fn wrong() -> String {
    page("<article><p>That's not the right answer.  Please wait one minute before trying again. (You guessed 12.)</p></article>")
}
fn wait(left: &str) -> String {
    page(&format!("<article><p>You gave an answer too recently; you have to wait after submitting an answer before trying again.  You have {left} left to wait. </p></article>"))
}
fn wrong_level() -> String {
    page("<article><p>You don't seem to be solving the right level.  Did you already complete it? </p></article>")
}
fn logged_out_input() -> String {
    "Puzzle inputs differ by user.  Please log in to get your puzzle input.\n".to_string()
}
fn logged_out_page() -> String {
    page("<article><p>To play, please identify yourself via one of these services:</p><p><a href=\"/auth/github\">[GitHub]</a> <a href=\"/auth/google\">[Google]</a></p></article>")
}
fn unknown() -> String {
    page("<article><p>The invented lighthouse keeper shrugs and says nothing useful.</p></article>")
}
fn day_page() -> String {
    page("<article class=\"day-desc\"><h2>--- Day 7: Invented Lights ---</h2><p>Count the lamps.</p></article>")
}

// ---------- the fake fetch ----------

#[derive(Clone, Default)]
struct Fake {
    seen: Arc<Mutex<Vec<Request>>>,
    replies: Arc<Mutex<Vec<Result<Response, Error>>>>,
}

impl Fake {
    fn replying(status: u16, body: &str) -> Self {
        let f = Fake::default();
        f.replies.lock().unwrap().push(Ok(Response {
            status,
            body: body.to_string(),
        }));
        f
    }
    fn failing(message: &str) -> Self {
        let f = Fake::default();
        f.replies
            .lock()
            .unwrap()
            .push(Err(Error::Transport(message.to_string())));
        f
    }
    fn requests(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }
}

impl Fetch for Fake {
    fn send(&self, request: &Request) -> Result<Response, Error> {
        self.seen.lock().unwrap().push(request.clone());
        let mut replies = self.replies.lock().unwrap();
        assert!(!replies.is_empty(), "the client sent an unexpected request");
        replies.remove(0)
    }
}

fn client(fake: &Fake) -> Client<Fake> {
    Client::new(fake.clone(), TOKEN, UA)
}

fn submit_with(status: u16, body: &str) -> Result<aoc_client::Submission, Error> {
    let fake = Fake::replying(status, body);
    client(&fake).submit(7, 1, "42")
}

// ---------- classification: one verdict word per page ----------

#[test]
fn classifies_right() {
    assert_eq!(classify(&right()), Ok(Verdict::Right));
}

#[test]
fn classifies_too_high() {
    assert_eq!(classify(&too_high()), Ok(Verdict::TooHigh));
}

#[test]
fn classifies_too_low() {
    assert_eq!(classify(&too_low()), Ok(Verdict::TooLow));
}

#[test]
fn classifies_plain_wrong() {
    // The page mentions waiting a minute, but it is a wrong answer.
    assert_eq!(classify(&wrong()), Ok(Verdict::Wrong));
}

#[test]
fn classifies_wait_with_minutes_and_seconds() {
    assert_eq!(
        classify(&wait("4m 30s")),
        Ok(Verdict::Wait { seconds: 270 })
    );
}

#[test]
fn classifies_wait_with_seconds_only() {
    assert_eq!(classify(&wait("45s")), Ok(Verdict::Wait { seconds: 45 }));
}

#[test]
fn classifies_wait_with_one_minute_exactly() {
    assert_eq!(classify(&wait("1m 0s")), Ok(Verdict::Wait { seconds: 60 }));
}

#[test]
fn classifies_wrong_level() {
    assert_eq!(classify(&wrong_level()), Ok(Verdict::WrongLevel));
}

#[test]
fn verdict_words() {
    assert_eq!(Verdict::Right.word(), "right");
    assert_eq!(Verdict::TooHigh.word(), "too-high");
    assert_eq!(Verdict::TooLow.word(), "too-low");
    assert_eq!(Verdict::Wrong.word(), "wrong");
    assert_eq!(Verdict::Wait { seconds: 9 }.word(), "wait");
    assert_eq!(Verdict::WrongLevel.word(), "wrong-level");
}

#[test]
fn unknown_page_stops_the_line() {
    let err = classify(&unknown()).unwrap_err();
    assert_ne!(err, Error::LoggedOut);
}

#[test]
fn empty_page_stops_the_line() {
    assert!(classify("").is_err());
}

#[test]
fn wait_page_without_a_readable_time_stops_the_line() {
    let p = page("<article><p>You gave an answer too recently; you have to wait after submitting an answer before trying again.</p></article>");
    assert!(classify(&p).is_err());
}

#[test]
fn page_with_contradicting_verdicts_stops_the_line() {
    let both = page("<article><p>That's the right answer!</p><p>That's not the right answer; your answer is too low.</p></article>");
    assert!(classify(&both).is_err());
}

#[test]
fn logged_out_page_is_its_own_error() {
    assert_eq!(classify(&logged_out_page()), Err(Error::LoggedOut));
    assert_eq!(classify(&logged_out_input()), Err(Error::LoggedOut));
}

// ---------- the requests the client builds ----------

#[test]
fn fetch_puzzle_sends_a_get_with_cookie_and_user_agent() {
    let fake = Fake::replying(200, &day_page());
    let body = client(&fake).fetch_puzzle(7).unwrap();
    assert_eq!(body, day_page());
    let reqs = fake.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, Method::Get);
    assert_eq!(reqs[0].url, "https://adventofcode.com/2026/day/7");
    assert_eq!(reqs[0].cookie, format!("session={TOKEN}"));
    assert_eq!(reqs[0].user_agent, UA);
    assert!(reqs[0].form.is_empty());
}

#[test]
fn fetch_input_sends_a_get_and_returns_the_body_verbatim() {
    let input = "3   4\n4   3\n2   5\n";
    let fake = Fake::replying(200, input);
    let body = client(&fake).fetch_input(25).unwrap();
    assert_eq!(body, input);
    let reqs = fake.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, Method::Get);
    assert_eq!(reqs[0].url, "https://adventofcode.com/2026/day/25/input");
    assert_eq!(reqs[0].cookie, format!("session={TOKEN}"));
    assert_eq!(reqs[0].user_agent, UA);
}

#[test]
fn submit_posts_level_and_answer_to_the_answer_url() {
    let fake = Fake::replying(200, &right());
    let sub = client(&fake).submit(7, 2, "1234,-5").unwrap();
    assert_eq!(sub.verdict, Verdict::Right);
    let reqs = fake.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, Method::Post);
    assert_eq!(reqs[0].url, "https://adventofcode.com/2026/day/7/answer");
    assert_eq!(reqs[0].cookie, format!("session={TOKEN}"));
    assert_eq!(reqs[0].user_agent, UA);
    assert_eq!(
        reqs[0].form,
        vec![
            ("level".to_string(), "2".to_string()),
            ("answer".to_string(), "1234,-5".to_string())
        ]
    );
}

#[test]
fn submit_keeps_the_full_response_page() {
    let sub = submit_with(200, &too_high()).unwrap();
    assert_eq!(sub.verdict, Verdict::TooHigh);
    assert_eq!(sub.page, too_high());
}

#[test]
fn submit_reports_each_verdict() {
    let cases: Vec<(String, Verdict)> = vec![
        (right(), Verdict::Right),
        (too_high(), Verdict::TooHigh),
        (too_low(), Verdict::TooLow),
        (wrong(), Verdict::Wrong),
        (wait("2m 5s"), Verdict::Wait { seconds: 125 }),
        (wrong_level(), Verdict::WrongLevel),
    ];
    for (body, want) in cases {
        assert_eq!(submit_with(200, &body).unwrap().verdict, want);
    }
}

// ---------- fail closed ----------

#[test]
fn submit_of_an_unknown_page_is_an_error() {
    assert!(submit_with(200, &unknown()).is_err());
}

#[test]
fn submit_with_a_server_error_is_an_error() {
    assert!(submit_with(500, &right()).is_err());
    assert!(submit_with(404, &right()).is_err());
}

#[test]
fn submit_when_logged_out_is_logged_out() {
    assert_eq!(
        submit_with(200, &logged_out_page()).unwrap_err(),
        Error::LoggedOut
    );
}

#[test]
fn fetch_input_when_logged_out_is_logged_out() {
    for status in [200, 400] {
        let fake = Fake::replying(status, &logged_out_input());
        assert_eq!(
            client(&fake).fetch_input(7).unwrap_err(),
            Error::LoggedOut,
            "status {status}"
        );
    }
}

#[test]
fn fetch_puzzle_when_logged_out_page_is_not_returned_as_a_puzzle() {
    let fake = Fake::replying(200, &logged_out_page());
    assert_eq!(client(&fake).fetch_puzzle(7).unwrap_err(), Error::LoggedOut);
}

#[test]
fn fetches_with_a_bad_status_are_errors() {
    for status in [302, 404, 500, 503] {
        let fake = Fake::replying(status, "nope");
        assert!(client(&fake).fetch_puzzle(7).is_err(), "puzzle {status}");
        let fake = Fake::replying(status, "nope");
        assert!(client(&fake).fetch_input(7).is_err(), "input {status}");
    }
}

#[test]
fn transport_failure_is_returned() {
    let fake = Fake::failing("curl exited 7");
    assert_eq!(
        client(&fake).fetch_input(7).unwrap_err(),
        Error::Transport("curl exited 7".to_string())
    );
    let fake = Fake::failing("curl exited 28");
    assert_eq!(
        client(&fake).submit(7, 1, "42").unwrap_err(),
        Error::Transport("curl exited 28".to_string())
    );
}

#[test]
fn bad_arguments_are_rejected_before_anything_is_sent() {
    let fake = Fake::default();
    let c = client(&fake);
    assert!(c.fetch_puzzle(0).is_err());
    assert!(c.fetch_puzzle(26).is_err());
    assert!(c.fetch_input(0).is_err());
    assert!(c.fetch_input(26).is_err());
    assert!(c.submit(0, 1, "1").is_err());
    assert!(c.submit(26, 1, "1").is_err());
    assert!(c.submit(7, 0, "1").is_err());
    assert!(c.submit(7, 3, "1").is_err());
    assert!(c.submit(7, 1, "").is_err());
    assert!(c.submit(7, 1, &"9".repeat(65)).is_err());
    assert!(c.submit(7, 1, "12 34").is_err());
    assert!(c.submit(7, 1, "a&level=2").is_err());
    assert!(c.submit(7, 1, "12\n").is_err());
    assert!(fake.requests().is_empty());
}

#[test]
fn boundary_arguments_are_accepted() {
    let fake = Fake::replying(200, &right());
    assert!(client(&fake).submit(1, 1, &"a".repeat(64)).is_ok());
    let fake = Fake::replying(200, &right());
    assert!(client(&fake).submit(25, 2, "0").is_ok());
}

// ---------- the curl invocation ----------

fn post_request() -> Request {
    Request {
        method: Method::Post,
        url: "https://adventofcode.com/2026/day/7/answer".to_string(),
        user_agent: UA.to_string(),
        cookie: format!("session={TOKEN}"),
        form: vec![
            ("level".to_string(), "1".to_string()),
            ("answer".to_string(), "42".to_string()),
        ],
    }
}

fn get_request() -> Request {
    Request {
        method: Method::Get,
        url: "https://adventofcode.com/2026/day/7/input".to_string(),
        user_agent: UA.to_string(),
        cookie: format!("session={TOKEN}"),
        form: vec![],
    }
}

#[test]
fn cookie_goes_on_stdin_and_never_in_the_arguments() {
    for req in [get_request(), post_request()] {
        let inv = curl_invocation(&req);
        assert!(inv.stdin.contains(TOKEN), "token must reach curl on stdin");
        for arg in &inv.args {
            assert!(!arg.contains(TOKEN), "token leaked into argument {arg:?}");
        }
    }
}

#[test]
fn curl_arguments_carry_the_url_and_user_agent() {
    let inv = curl_invocation(&get_request());
    assert!(inv.args.iter().any(|a| a == &get_request().url));
    assert!(inv.args.iter().any(|a| a == UA));
}

#[test]
fn curl_post_carries_the_form_fields() {
    let inv = curl_invocation(&post_request());
    let joined = inv.args.join("\n");
    assert!(joined.contains("level=1"));
    assert!(joined.contains("answer=42"));
    assert!(inv.args.iter().any(|a| a.contains("/day/7/answer")));
}

#[test]
fn curl_get_carries_no_form() {
    let inv = curl_invocation(&get_request());
    let joined = inv.args.join("\n");
    assert!(!joined.contains("level="));
    assert!(!joined.contains("answer="));
}
