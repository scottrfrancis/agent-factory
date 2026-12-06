//! The rules' thresholds, `config/alarms.toml`. Every table and field is required and no other
//! is allowed, so a misspelt threshold stops the helper instead of falling back to a default.

use serde::Deserialize;

/// Seconds in a day.
pub const DAY: u64 = 86_400;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub budget: Budget,
    pub projection: Projection,
    pub outside_purpose: OutsidePurpose,
    pub slow_run: SlowRun,
    pub repeat: Repeat,
}

/// The fractions of a key's budget that raise the `low` and the `high` budget alarms.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub warning: f64,
    pub critical: f64,
}

/// The date a key's last 24 hours of spend is carried forward to, `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub until: String,
}

/// The rise in dollars over 15 minutes that is spend outside a key's purpose.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutsidePurpose {
    pub usd: f64,
}

/// How many times its rig's 90th percentile a run may take before it is slow.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlowRun {
    pub factor: f64,
}

/// How often a `high` alarm posts again while it holds.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub high_hours: u64,
}

impl Config {
    /// Reads and checks the TOML text: the fractions in `0 < warning <= critical <= 1`, a valid
    /// date, a rise that is not negative, a factor above zero and a repeat of at least an hour.
    pub fn parse(text: &str) -> Result<Config, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        let b = &c.budget;
        if !(b.warning > 0.0 && b.warning <= b.critical && b.critical <= 1.0) {
            return Err(format!("budget fractions {} and {} are not 0 < warning <= critical <= 1", b.warning, b.critical));
        }
        if day_number(&c.projection.until).is_none() {
            return Err(format!("projection date {:?} is not YYYY-MM-DD", c.projection.until));
        }
        if !(c.outside_purpose.usd >= 0.0 && c.outside_purpose.usd.is_finite()) {
            return Err(format!("outside_purpose usd {} is not a sum of dollars", c.outside_purpose.usd));
        }
        if !(c.slow_run.factor > 0.0 && c.slow_run.factor.is_finite()) {
            return Err(format!("slow_run factor {} is not above zero", c.slow_run.factor));
        }
        if c.repeat.high_hours == 0 {
            return Err("repeat high_hours is zero".into());
        }
        Ok(c)
    }

    /// The end of the projection's date, 00:00 UTC on the day after it, in seconds since the
    /// epoch: spend runs through the whole of the last day.
    pub fn horizon(&self) -> u64 {
        day_number(&self.projection.until).map_or(0, |d| (d + 1) * DAY)
    }

    /// The seconds between two posts of a `high` alarm that holds.
    pub fn repeat_seconds(&self) -> u64 {
        self.repeat.high_hours * 3600
    }
}

/// The days from 1970-01-01 to a date `YYYY-MM-DD` from 1970 on, by the civil calendar
/// (Howard Hinnant's `days_from_civil`).
pub fn day_number(date: &str) -> Option<u64> {
    if !factory_core::status::is_date(date) {
        return None;
    }
    let y: u64 = date[..4].parse().ok()?;
    let m: u64 = date[5..7].parse().ok()?;
    let d: u64 = date[8..].parse().ok()?;
    // A year that starts in March puts the leap day last.
    let y = if m <= 2 { y.checked_sub(1)? } else { y };
    let era = y / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe).checked_sub(719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SHIPPED: &str = include_str!("../../../config/alarms.toml");

    fn with(from: &str, to: &str) -> Result<Config, String> {
        assert!(SHIPPED.contains(from), "{from}");
        Config::parse(&SHIPPED.replace(from, to))
    }

    #[test]
    fn the_shipped_file_holds_the_plans_thresholds() {
        let c = Config::parse(SHIPPED).unwrap();
        assert_eq!((c.budget.warning, c.budget.critical), (0.5, 0.8));
        assert_eq!(c.projection.until, "2026-12-25");
        assert_eq!(c.outside_purpose.usd, 0.5);
        assert_eq!(c.slow_run.factor, 2.0);
        assert_eq!(c.repeat.high_hours, 12);
        assert_eq!(c.repeat_seconds(), 43_200);
        // 2026-12-26T00:00:00Z.
        assert_eq!(c.horizon(), 1_798_243_200);
    }

    #[test]
    fn days_are_counted_from_the_epoch_across_months_and_leap_days() {
        for (date, n) in [
            ("1970-01-01", 0),
            ("2000-03-01", 11_017),
            ("2024-02-29", 19_782),
            ("2026-01-31", 20_484),
            ("2026-02-01", 20_485),
            ("2026-12-06", 20_793),
            ("2026-12-25", 20_812),
        ] {
            assert_eq!(day_number(date), Some(n), "{date}");
        }
        assert_eq!(day_number("1969-12-31"), None);
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("25 December"), None);
    }

    #[test]
    fn a_missing_misspelt_or_extra_field_is_refused() {
        assert!(with("warning = 0.5\n", "").is_err());
        assert!(with("high_hours", "high_hour").is_err());
        assert!(with("[slow_run]\n", "[slow_run]\nlimit = 3\n").is_err());
        assert!(Config::parse("not toml = = 1").is_err());
    }

    #[test]
    fn thresholds_out_of_range_are_refused() {
        assert!(with("warning = 0.5", "warning = 0").is_err());
        assert!(with("warning = 0.5", "warning = 0.9").is_err(), "warning above critical");
        assert!(with("warning = 0.5", "warning = 0.8").is_ok(), "warning equal to critical");
        assert!(with("critical = 0.8", "critical = 1.0").is_ok());
        assert!(with("critical = 0.8", "critical = 1.5").is_err());
        assert!(with("2026-12-25", "2026-12-32").is_err());
        assert!(with("usd = 0.5", "usd = -0.5").is_err());
        assert!(with("usd = 0.5", "usd = 0.0").is_ok());
        assert!(with("usd = 0.5", "usd = inf").is_err());
        assert!(with("factor = 2.0", "factor = 0.0").is_err());
        assert!(with("factor = 2.0", "factor = inf").is_err());
        assert!(with("factor = 2.0", "factor = 0.1").is_ok());
        assert!(with("high_hours = 12", "high_hours = 0").is_err());
        assert!(with("high_hours = 12", "high_hours = 1").is_ok());
    }
}
