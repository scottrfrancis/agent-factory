//! The unlock clock. Puzzles unlock at 00:00 EST, a fixed UTC-5 offset with
//! no daylight-saving change during the event.

const EST_OFFSET_SECONDS: i64 = 5 * 3600;
const DAY_SECONDS: i64 = 86_400;

/// The puzzle day unlocked at `now` (Unix seconds): the EST calendar day
/// when the EST date is December 1 to 25, else `None`.
pub fn unlock_day(now: i64) -> Option<u8> {
    let est = now - EST_OFFSET_SECONDS;
    let (_, month, day) = civil_from_days(est.div_euclid(DAY_SECONDS));
    (month == 12 && (1..=25).contains(&day)).then_some(day as u8)
}

/// Year, month and day for a count of days since 1970-01-01, after Howard
/// Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(20454), (2026, 1, 1));
        assert_eq!(civil_from_days(20454 + 334), (2026, 12, 1));
        assert_eq!(civil_from_days(11016), (2000, 2, 29));
    }

    #[test]
    fn far_dates_do_not_panic() {
        assert_eq!(unlock_day(i64::MIN / 2), None);
        assert_eq!(unlock_day(i64::MAX / 2), None);
    }
}
