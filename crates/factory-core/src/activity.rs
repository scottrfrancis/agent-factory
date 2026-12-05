//! The Control Tower's activity table (docs/plan.md#control-tower): what a component is doing
//! now, as the code `af_activity{component}` carries. A code is never reused or renumbered, and
//! a component counts as busy in codes 1 to 9. The dashboard's value mappings follow this table.

/// The activity table: code and word, in code order.
pub const ACTIVITIES: &[(u8, &str)] = &[
    (0, "idle"),
    (1, "working"),
    (2, "writing suite"),
    (3, "revising suite"),
    (4, "model"),
    (5, "tools"),
    (6, "checking"),
    (7, "rebuilding"),
    (8, "mutating"),
    (9, "submitting"),
    (10, "cooling down"),
    (11, "failed"),
    (12, "stopped"),
];

/// `idle`.
pub const IDLE: u8 = 0;
/// `working`.
pub const WORKING: u8 = 1;
/// `writing suite`.
pub const WRITING_SUITE: u8 = 2;
/// `model`: waiting for or reading a model's reply.
pub const MODEL: u8 = 4;
/// `tools`: running a tool call.
pub const TOOLS: u8 = 5;
/// `checking`.
pub const CHECKING: u8 = 6;
/// `failed`.
pub const FAILED: u8 = 11;
/// `stopped`: `STOP` exists.
pub const STOPPED: u8 = 12;

/// The code of an activity word.
pub fn code(word: &str) -> Option<u8> {
    ACTIVITIES.iter().find(|(_, w)| *w == word).map(|(c, _)| *c)
}

/// The word of an activity code.
pub fn word(code: u8) -> Option<&'static str> {
    ACTIVITIES.iter().find(|(c, _)| *c == code).map(|(_, w)| *w)
}

/// A component counts as busy in codes 1 to 9.
pub fn is_busy(code: u8) -> bool {
    (1..=9).contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_in_order() {
        for (i, (c, _)) in ACTIVITIES.iter().enumerate() {
            assert_eq!(usize::from(*c), i);
        }
        assert_eq!(word(MODEL), Some("model"));
        assert_eq!(word(TOOLS), Some("tools"));
        assert_eq!(word(STOPPED), Some("stopped"));
        assert_eq!(code("idle"), Some(IDLE));
    }
}
