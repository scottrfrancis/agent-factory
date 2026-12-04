//! The pollers (docs/plan.md#pollers).
//!
//! A poller reads issues or comments on a cadence and starts work only when
//! something new arrives. This crate holds the decisions both hosts share:
//! the poll schedules, conditional requests by ETag, the `STOP` file, and the
//! filter that keeps only new comments from the expected account. The
//! comment filter follows data-diode list control: only an allow-listed
//! account can start work.

use std::path::Path;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
const TEN_MINUTES: Duration = Duration::from_secs(600);
const FIFTEEN_MINUTES: Duration = Duration::from_secs(900);

/// Pacific time in December is UTC-8, with no daylight-saving change during
/// the event.
const PACIFIC_OFFSET_SECS: i64 = -8 * 3_600;
const DAY_SECS: i64 = 86_400;
/// 21:00 Pacific, the start of dev's one-minute window.
const FAST_WINDOW_START_SECS: i64 = 21 * 3_600;
/// hasami polls a puzzle issue every minute for this long after it opens.
const HASAMI_FAST_WINDOW_SECS: i64 = 2 * 3_600;

/// Seconds since midnight Pacific (December, UTC-8) for a Unix time.
fn pacific_seconds_of_day(now: i64) -> i64 {
    (now + PACIFIC_OFFSET_SECS).rem_euclid(DAY_SECS)
}

/// dev's puzzle-issue interval: one minute from 21:00:00 Pacific up to but
/// not including 00:00:00, ten minutes otherwise.
pub fn dev_puzzle_interval(now: i64) -> Duration {
    if pacific_seconds_of_day(now) >= FAST_WINDOW_START_SECS {
        MINUTE
    } else {
        TEN_MINUTES
    }
}

/// dev's build-issue interval: one minute while any build issue is open,
/// `None` (no polling) otherwise.
pub fn dev_build_interval(open_build_issues: usize) -> Option<Duration> {
    (open_build_issues > 0).then_some(MINUTE)
}

/// hasami's interval for a puzzle issue's comments: one minute while
/// `now - opened_at` is under two hours, fifteen minutes from exactly two
/// hours on.
pub fn hasami_puzzle_interval(opened_at: i64, now: i64) -> Duration {
    if now.saturating_sub(opened_at) < HASAMI_FAST_WINDOW_SECS {
        MINUTE
    } else {
        FIFTEEN_MINUTES
    }
}

/// hasami's interval for a build issue's comments: one minute.
pub fn hasami_build_interval() -> Duration {
    MINUTE
}

/// Whether a conditional request found the resource changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// 200: the resource changed and there is new content to read.
    Changed,
    /// 304: nothing changed; this request cost nothing against the limit.
    Unchanged,
}

/// Conditional-request state for one polled resource: the last ETag seen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conditional {
    etag: Option<String>,
}

impl Conditional {
    /// A fresh state with no ETag, so the first request is unconditional.
    pub fn new() -> Self {
        Self::default()
    }

    /// The `If-None-Match` header to send, once an ETag is known.
    pub fn header(&self) -> Option<(String, String)> {
        self.etag
            .as_ref()
            .map(|etag| ("If-None-Match".to_string(), etag.clone()))
    }

    /// Record a response. 304 keeps the stored ETag and is `Unchanged`; any
    /// other status is `Changed` and stores the response's ETag, if any.
    pub fn observe(&mut self, status: u16, etag: Option<&str>) -> Freshness {
        if status == 304 {
            return Freshness::Unchanged;
        }
        if let Some(etag) = etag {
            self.etag = Some(etag.to_string());
        }
        Freshness::Changed
    }
}

/// True while `dir/STOP` exists, whatever its contents.
pub fn stop_requested(dir: &Path) -> bool {
    dir.join("STOP").exists()
}

/// One issue comment, as the poller sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: u64,
    pub author: String,
    pub body: String,
}

/// The comments from `expected_author` (exact match) whose id is above
/// `last_seen_id`, in input order. Comments from any other account are
/// ignored and do not hide later ones.
pub fn fresh_comments(
    comments: &[Comment],
    expected_author: &str,
    last_seen_id: Option<u64>,
) -> Vec<Comment> {
    comments
        .iter()
        .filter(|c| c.author == expected_author)
        .filter(|c| last_seen_id.is_none_or(|seen| c.id > seen))
        .cloned()
        .collect()
}
