//! Picks the gate's work from an issue's comments. Only comments that parse
//! as a result from Scott's account or a verdict from the bot account count;
//! everything else is ignored (data-diode list control), a
//! `factory-feedback v1` comment among them.
//!
//! A rejection holds the part (B-66): a puzzle result posted before the
//! newest `too-high`, `too-low` or `wrong` verdict on the thread is never
//! pending, whether or not it has a verdict of its own, since the controller
//! comments a new agreed answer once the hold ends. A rerun is never held:
//! each line's result there is answered on its own from the ledger.

use factory_core::thread::REJECTION_RESULTS;
use factory_core::{AgreedResult, ResultComment, Verdict};

use crate::Other;

/// One issue comment, in thread order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadComment {
    pub author: String,
    pub body: String,
}

/// The result the gate takes next. For a puzzle, the oldest result comment
/// posted after the newest rejection that no later verdict answers, first
/// past the post (docs/plan.md#gate). For a build issue, the newest result,
/// since a retry replaces the earlier one, unless a later verdict answers it.
pub fn pending_result(comments: &[ThreadComment]) -> Option<ResultComment> {
    pending(comments, true).map(|a| a.result)
}

/// [`pending_result`] with the lines the result names (B-66).
pub fn pending_agreed(comments: &[ThreadComment]) -> Option<AgreedResult> {
    pending(comments, true)
}

/// The result a rerun takes next: [`pending_result`] without the hold, so
/// every line's result is answered.
pub fn pending_unheld_result(comments: &[ThreadComment]) -> Option<AgreedResult> {
    pending(comments, false)
}

fn pending(comments: &[ThreadComment], held: bool) -> Option<AgreedResult> {
    let results: Vec<(usize, AgreedResult)> = comments
        .iter()
        .enumerate()
        .filter_map(|(i, c)| AgreedResult::parse(&c.author, &c.body).ok().map(|r| (i, r)))
        .collect();
    let verdicts: Vec<(usize, Verdict)> = comments
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Verdict::parse(&c.author, &c.body).ok().map(|v| (i, v)))
        .collect();
    let answered = |at: usize, commit: &str| verdicts.iter().any(|(i, v)| *i > at && v.commit == commit);
    let (at, newest) = results.last()?;
    if newest.result.kind == "build" {
        return (!answered(*at, &newest.result.commit)).then(|| newest.clone());
    }
    let hold = verdicts
        .iter()
        .filter(|(_, v)| held && REJECTION_RESULTS.contains(&v.result.as_str()))
        .map(|(i, _)| *i)
        .max();
    results
        .into_iter()
        .filter(|(at, _)| hold.is_none_or(|h| *at > h))
        .find(|(at, r)| r.result.kind == "puzzle" && !answered(*at, &r.result.commit))
        .map(|(_, r)| r)
}

/// The newest puzzle result of each rig other than `rig` for `part`.
pub fn other_candidates(comments: &[ThreadComment], part: u8, rig: &str) -> Vec<Other> {
    let mut others: Vec<Other> = Vec::new();
    for c in comments.iter().rev() {
        let Ok(r) = ResultComment::parse(&c.author, &c.body) else { continue };
        if r.kind == "puzzle" && r.part == Some(part) && r.rig != rig && !others.iter().any(|o| o.rig == r.rig) {
            others.push(Other { rig: r.rig, commit: r.commit });
        }
    }
    others
}


#[cfg(test)]
mod tests {
    use super::*;
    use factory_core::{HASAMI_ACCOUNT, SCOTT_ACCOUNT};

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn result(rig: &str, commit: &str) -> ThreadComment {
        let r = ResultComment {
            kind: "puzzle".into(),
            part: Some(1),
            rig: rig.into(),
            branch: format!("solve/day-07-{rig}"),
            base: A.into(),
            commit: commit.into(),
            answer: Some("42".into()),
            tests: None,
        };
        ThreadComment { author: SCOTT_ACCOUNT.into(), body: r.render() }
    }

    fn verdict(commit: &str) -> ThreadComment {
        let v = Verdict { commit: commit.into(), answer: Some("42".into()), result: "mismatch".into(), wait_seconds: None };
        ThreadComment { author: HASAMI_ACCOUNT.into(), body: v.render() }
    }

    #[test]
    fn the_newest_unanswered_result_is_pending() {
        let thread = [result("rig-a", A), verdict(A), result("rig-b", B)];
        assert_eq!(pending_result(&thread).unwrap().commit, B);
        let thread = [result("rig-a", A), verdict(A)];
        assert!(pending_result(&thread).is_none());
    }

    #[test]
    fn the_oldest_unanswered_puzzle_result_is_pending() {
        let thread = [result("rig-a", A), result("rig-b", B)];
        assert_eq!(pending_result(&thread).unwrap().commit, A);
        let thread = [result("rig-a", A), result("rig-b", B), verdict(A)];
        assert_eq!(pending_result(&thread).unwrap().commit, B);
    }

    #[test]
    fn a_result_from_another_account_is_ignored() {
        let mut forged = result("rig-a", B);
        forged.author = "someone-else".into();
        let thread = [result("rig-a", A), verdict(A), forged];
        assert!(pending_result(&thread).is_none());
    }

    fn rejection(commit: &str, word: &str) -> ThreadComment {
        let v = Verdict { commit: commit.into(), answer: Some("42".into()), result: word.into(), wait_seconds: None };
        ThreadComment { author: HASAMI_ACCOUNT.into(), body: v.render() }
    }

    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn a_result_posted_before_the_newest_rejection_is_never_pending() {
        for word in ["too-high", "too-low", "wrong"] {
            let thread = [result("rig-a", A), result("rig-b", B), rejection(A, word)];
            assert!(pending_result(&thread).is_none(), "{word}");
            let thread = [result("rig-a", A), result("rig-b", B), rejection(A, word), result("rig-c", C)];
            assert_eq!(pending_result(&thread).unwrap().commit, C, "{word}");
        }
        let thread = [result("rig-a", A), result("rig-b", B), verdict(A)];
        assert_eq!(pending_result(&thread).unwrap().commit, B, "a mismatch holds nothing");
    }

    #[test]
    fn a_rerun_is_never_held() {
        let thread = [result("rig-a", A), result("rig-b", B), rejection(A, "too-high")];
        assert_eq!(pending_unheld_result(&thread).unwrap().result.commit, B);
        assert!(pending_unheld_result(&[result("rig-a", A), rejection(A, "wrong")]).is_none());
    }

    #[test]
    fn the_pending_agreed_result_carries_the_lines_it_names() {
        let mut named = result("rig-a", A);
        named.body = named.body.replace("\nbranch:", "\nrigs: rig-a, rig-b\nbranch:");
        let a = pending_agreed(&[named.clone()]).unwrap();
        assert_eq!((a.result.commit.as_str(), a.lines()), (A, vec!["rig-a".to_string(), "rig-b".to_string()]));
        assert!(pending_agreed(&[named, rejection(A, "too-low")]).is_none());
        assert_eq!(pending_agreed(&[result("rig-a", A)]).unwrap().rigs, None);
    }

    #[test]
    fn others_are_the_newest_result_of_each_other_rig() {
        let thread = [result("rig-b", A), result("rig-b", B), result("rig-a", A)];
        assert_eq!(other_candidates(&thread, 1, "rig-a"), vec![Other { rig: "rig-b".into(), commit: B.into() }]);
        assert!(other_candidates(&thread, 2, "rig-a").is_empty());
    }
}
