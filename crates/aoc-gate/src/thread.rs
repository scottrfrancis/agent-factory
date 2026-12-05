//! Picks the gate's work from an issue's comments. Only comments that parse
//! as a result from Scott's account or a verdict from the bot account count;
//! everything else is ignored (data-diode list control).

use factory_core::{ResultComment, Verdict};

use crate::Other;

/// One issue comment, in thread order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadComment {
    pub author: String,
    pub body: String,
}

/// The result the gate takes next. For a puzzle, the oldest result comment
/// that no later verdict answers, first past the post (docs/plan.md#gate).
/// For a build issue, the newest result, since a retry replaces the earlier
/// one, unless a later verdict answers it.
pub fn pending_result(comments: &[ThreadComment]) -> Option<ResultComment> {
    let results: Vec<(usize, ResultComment)> = comments
        .iter()
        .enumerate()
        .filter_map(|(i, c)| ResultComment::parse(&c.author, &c.body).ok().map(|r| (i, r)))
        .collect();
    let answered = |at: usize, commit: &str| {
        comments[at + 1..]
            .iter()
            .filter_map(|c| Verdict::parse(&c.author, &c.body).ok())
            .any(|v| v.commit == commit)
    };
    let (at, newest) = results.last()?;
    if newest.kind == "build" {
        return (!answered(*at, &newest.commit)).then(|| newest.clone());
    }
    results.into_iter().find(|(at, r)| r.kind == "puzzle" && !answered(*at, &r.commit)).map(|(_, r)| r)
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

    #[test]
    fn others_are_the_newest_result_of_each_other_rig() {
        let thread = [result("rig-b", A), result("rig-b", B), result("rig-a", A)];
        assert_eq!(other_candidates(&thread, 1, "rig-a"), vec![Other { rig: "rig-b".into(), commit: B.into() }]);
        assert!(other_candidates(&thread, 2, "rig-a").is_empty());
    }
}
