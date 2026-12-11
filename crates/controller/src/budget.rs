//! Keep solving when a key runs out (docs/plan.md#controller, B-41).
//!
//! Before it starts a seat the controller reads that key's spend and budget
//! from the proxy's `/key/info`, as the Control Tower's probe does, and skips
//! a seat with less than its `min_left_usd` left (B-88), [`MIN_LEFT_USD`] unless
//! `config/rigs.toml` says otherwise. A run the proxy refuses
//! partway for its budget ends the same way, read from the harness's error.
//! Either way the seat is `budget-out` on the part: never rerun there, never
//! a local failure, and never a reason to write `STOP`. Pure logic, so the
//! program only wires `curl` and the run files around it.

/// The least a key must have left for a seat to start, in dollars, when `config/rigs.toml`
/// sets no `min_left_usd`.
pub const MIN_LEFT_USD: f64 = 0.50;

/// The word the part's state, the run record and the floor use for a seat
/// whose key is spent.
pub const BUDGET_OUT: &str = "budget-out";

/// The text LiteLLM puts in its error when it refuses a call for the key's budget.
pub const REFUSAL_TEXT: &str = "Budget has been exceeded";

/// Whether a key with `info`, its `(spend, max_budget)` from `/key/info`, may
/// start a seat: at least [`MIN_LEFT_USD`] left. A key the proxy gave no
/// answer for counts as having budget, so a probe that fails never holds a
/// seat back.
pub fn has_budget(info: Option<(f64, f64)>) -> bool {
    has_left(info, MIN_LEFT_USD)
}

/// [`has_budget`] for a seat that needs `min_left` dollars left.
pub fn has_left(info: Option<(f64, f64)>, min_left: f64) -> bool {
    match info {
        None => true,
        // Whole cents, so $0.50 left is exactly enough despite float rounding.
        Some((spend, budget)) => ((budget - spend) * 100.0).round() >= (min_left * 100.0).round(),
    }
}

/// Whether a run's stream or standard error shows the proxy refusing it for
/// the key's budget.
pub fn refused_for_budget(stream: &str, stderr: &str) -> bool {
    stream.contains(REFUSAL_TEXT) || stderr.contains(REFUSAL_TEXT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifty_cents_left_is_enough_and_less_is_not() {
        assert!(has_budget(Some((9.5, 10.0))));
        assert!(has_budget(Some((5.0, 10.0))));
        assert!(!has_budget(Some((9.51, 10.0))));
        assert!(!has_budget(Some((9.6, 10.0))));
        assert!(!has_budget(Some((10.01, 10.0))));
    }

    #[test]
    fn a_seat_needs_its_own_minimum_left() {
        assert!(has_left(Some((8.0, 10.0)), 2.0));
        assert!(!has_left(Some((8.01, 10.0)), 2.0));
        assert!(has_left(Some((9.9, 10.0)), 0.1));
        assert!(has_left(None, 5.0));
    }

    #[test]
    fn a_key_with_no_answer_has_budget() {
        assert!(has_budget(None));
    }

    #[test]
    fn a_refusal_is_read_from_the_stream_or_stderr() {
        let refusal = "API Error: 400 Budget has been exceeded! Current cost: 10.01, Max budget: 10.0";
        assert!(refused_for_budget(refusal, ""));
        assert!(refused_for_budget("", refusal));
        assert!(!refused_for_budget("{\"type\":\"result\",\"subtype\":\"success\"}", "warning"));
    }
}
