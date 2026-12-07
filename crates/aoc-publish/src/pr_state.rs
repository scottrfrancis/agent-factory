//! The public repo's answer to whether a day's PR exists: the output of
//! `gh pr list ... --json state --jq .[].state`, one state per line.

use crate::Error;

/// True when any line of `states` is `OPEN` or `MERGED`. Blank output, or
/// lines that all read `CLOSED`, mean no PR counts, so the day is published
/// again. Any other line fails, whatever the rest says, and the message does
/// not repeat what `gh` printed.
pub fn pr_open_or_merged(states: &str) -> Result<bool, Error> {
    let mut counts = false;
    for (n, line) in states.trim().lines().enumerate() {
        match line.trim() {
            "OPEN" | "MERGED" => counts = true,
            "CLOSED" => {}
            _ => return Err(Error::Repo(format!("gh pr list gave an unknown state on line {}", n + 1))),
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_output_means_no_pr() {
        for text in ["", "\n", "  \n"] {
            assert!(!pr_open_or_merged(text).unwrap(), "{text:?}");
        }
    }

    #[test]
    fn an_open_or_a_merged_pr_counts() {
        for text in ["OPEN", "MERGED", "OPEN\n", "MERGED\r\n"] {
            assert!(pr_open_or_merged(text).unwrap(), "{text:?}");
        }
    }

    #[test]
    fn closed_prs_alone_do_not_count() {
        for text in ["CLOSED", "CLOSED\n", "CLOSED\nCLOSED\n"] {
            assert!(!pr_open_or_merged(text).unwrap(), "{text:?}");
        }
    }

    #[test]
    fn a_closed_pr_beside_an_open_or_merged_one_counts_in_either_order() {
        for text in ["CLOSED\nMERGED", "MERGED\nCLOSED", "CLOSED\nOPEN\n", "OPEN\nCLOSED\n", "CLOSED\nCLOSED\nOPEN"] {
            assert!(pr_open_or_merged(text).unwrap(), "{text:?}");
        }
    }

    #[test]
    fn any_other_line_fails_even_beside_an_open_pr() {
        for text in [
            "DRAFT",
            "garbage",
            "open",
            "Merged",
            "OPEN MERGED",
            "1",
            "CLOSED\nDRAFT",
            "OPEN\ngarbage",
            "garbage\nOPEN",
            "MERGED\n\nCLOSED",
        ] {
            assert!(matches!(pr_open_or_merged(text), Err(Error::Repo(_))), "{text:?}");
        }
    }

    #[test]
    fn the_failure_does_not_repeat_the_output() {
        let e = pr_open_or_merged("OPEN\nsecret-word").unwrap_err();
        assert!(!e.to_string().contains("secret-word"), "{e}");
    }
}
