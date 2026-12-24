/// How long ago `timestamp` was, as a short label: `now`, `5m`, `2h`, `3d`,
/// `2w`, `4mo` or `1y`. Both arguments are seconds since the Unix epoch.
pub fn age(now: i64, timestamp: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    const WEEK: i64 = 7 * DAY;
    const MONTH: i64 = 30 * DAY;
    const YEAR: i64 = 365 * DAY;

    let seconds = now - timestamp;
    if seconds < MINUTE {
        "now".to_owned()
    } else if seconds < HOUR {
        format!("{}m", seconds / MINUTE)
    } else if seconds < DAY {
        format!("{}h", seconds / HOUR)
    } else if seconds < WEEK {
        format!("{}d", seconds / DAY)
    } else if seconds < MONTH {
        format!("{}w", seconds / WEEK)
    } else if seconds < YEAR {
        format!("{}mo", seconds / MONTH)
    } else {
        format!("{}y", seconds / YEAR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    #[test]
    fn picks_the_largest_unit_that_fits() {
        let now = 1_700_000_000;
        let cases = [
            (0, "now"),
            (59, "now"),
            (MINUTE, "1m"),
            (59 * MINUTE, "59m"),
            (HOUR, "1h"),
            (23 * HOUR, "23h"),
            (DAY, "1d"),
            (6 * DAY, "6d"),
            (7 * DAY, "1w"),
            (29 * DAY, "4w"),
            (30 * DAY, "1mo"),
            (364 * DAY, "12mo"),
            (365 * DAY, "1y"),
            (800 * DAY, "2y"),
        ];

        for (seconds_ago, expected) in cases {
            assert_eq!(age(now, now - seconds_ago), expected, "{seconds_ago}s ago");
        }
    }

    #[test]
    fn timestamp_in_the_future_reads_as_now() {
        assert_eq!(age(1_000, 5_000), "now");
    }
}
