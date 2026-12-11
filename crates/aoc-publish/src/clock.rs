//! When a day is over. Puzzles unlock at 05:00 UTC (00:00 EST), so day `d`
//! is over at 05:00 UTC on December `d`+1, and day 25 on December 26.

const DAY_SECONDS: i64 = 86_400;
const UNLOCK_SECONDS: i64 = 5 * 3600;
/// Days from 1970-01-01 to 2026-12-01.
const DEC_1_2026: i64 = 20_454 + 334;

/// Unix seconds at which `day` of the 2026 event is over.
pub fn day_over_at(day: u8) -> i64 {
    (DEC_1_2026 + i64::from(day)) * DAY_SECONDS + UNLOCK_SECONDS
}

/// The day whose publication falls due in the unlock period holding `now`:
/// day `d` from its end (05:00 UTC on December `d`+1) until the next
/// unlock. `None` outside December 2 to 27 05:00 UTC.
pub fn due_day(now: i64) -> Option<u8> {
    (1..=25u8).find(|&d| (day_over_at(d)..day_over_at(d) + DAY_SECONDS).contains(&now))
}

/// The last day of the event over at `now`, or `None` before day 1 is.
pub fn last_day_over(now: i64) -> Option<u8> {
    (1..=25u8).rev().find(|&d| now >= day_over_at(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_one_ends_at_the_second_unlock() {
        // 2026-12-02T05:00:00Z
        assert_eq!(day_over_at(1), 1_796_187_600);
    }

    #[test]
    fn due_day_bounds() {
        assert_eq!(due_day(day_over_at(1) - 1), None);
        assert_eq!(due_day(day_over_at(1)), Some(1));
        assert_eq!(due_day(day_over_at(2) - 1), Some(1));
        assert_eq!(due_day(day_over_at(25)), Some(25));
        assert_eq!(due_day(day_over_at(25) + DAY_SECONDS), None);
    }

    #[test]
    fn the_last_day_over_is_the_one_the_last_unlock_ended() {
        assert_eq!(last_day_over(day_over_at(1) - 1), None);
        assert_eq!(last_day_over(day_over_at(1)), Some(1));
        assert_eq!(last_day_over(day_over_at(4) - 1), Some(3));
        assert_eq!(last_day_over(day_over_at(25) + 30 * DAY_SECONDS), Some(25));
    }
}
