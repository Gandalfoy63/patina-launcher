//! The few date formats stores use, turned into Unix seconds (UTC).

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const SECONDS_PER_DAY: i64 = 86_400;

/// Days since 1970-01-01 for a date in the proleptic Gregorian calendar
/// (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date for days since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// Year, month and day (UTC) of a Unix time.
pub fn civil_date(unix: i64) -> (i64, u32, u32) {
    civil_from_days(unix.div_euclid(SECONDS_PER_DAY))
}

fn is_valid(month: u32, day: u32) -> bool {
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Unix seconds at midnight UTC.
pub fn unix_date(year: i64, month: u32, day: u32) -> Option<i64> {
    is_valid(month, day).then(|| days_from_civil(year, month, day) * SECONDS_PER_DAY)
}

fn month_number(word: &str) -> Option<u32> {
    let prefix: String = word
        .chars()
        .take(3)
        .collect::<String>()
        .to_ascii_lowercase();
    let index = MONTHS.iter().position(|month| *month == prefix)?;
    u32::try_from(index + 1).ok()
}

/// Steam's English dates: `Sep 17, 2020` or `17 Sep, 2020`. Vague dates
/// such as `Q1 2027` or `Coming soon` give `None`.
pub fn parse_store_date(text: &str) -> Option<i64> {
    let words: Vec<&str> = text
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect();
    let [first, second, third] = words.as_slice() else {
        return None;
    };
    let year: i64 = third.parse().ok()?;
    let (month, day) = match month_number(first) {
        Some(month) => (month, second.parse().ok()?),
        None => (month_number(second)?, first.parse().ok()?),
    };
    unix_date(year, month, day)
}

/// `2026-12-20T16:00:00.000Z`, as Epic sends it.
pub fn parse_iso8601_utc(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    let time = time.trim_end_matches('Z');
    let time = time.split('.').next()?;
    let mut time_parts = time.split(':');
    let hours: i64 = time_parts.next()?.parse().ok()?;
    let minutes: i64 = time_parts.next()?.parse().ok()?;
    let seconds: i64 = time_parts.next().unwrap_or("0").parse().ok()?;
    let is_valid_time =
        (0..24).contains(&hours) && (0..60).contains(&minutes) && (0..61).contains(&seconds);
    if !is_valid_time {
        return None;
    }
    Some(unix_date(year, month, day)? + hours * 3600 + minutes * 60 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_dates() {
        assert_eq!(unix_date(1970, 1, 1), Some(0));
        assert_eq!(unix_date(2000, 3, 1), Some(951_868_800));
        assert_eq!(unix_date(2020, 9, 17), Some(1_600_300_800));
        assert_eq!(unix_date(2020, 13, 1), None);
    }

    #[test]
    fn converts_back_to_calendar_dates() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(951_868_800), (2000, 3, 1));
        assert_eq!(civil_date(951_868_799), (2000, 2, 29));
        assert_eq!(civil_date(-1), (1969, 12, 31));
        for (year, month, day) in [(2024, 2, 29), (2026, 12, 20), (1999, 12, 31)] {
            let unix = unix_date(year, month, day).expect("valid");
            assert_eq!(civil_date(unix + 3600), (year, month, day));
        }
    }

    #[test]
    fn reads_both_steam_date_orders() {
        assert_eq!(parse_store_date("Sep 17, 2020"), Some(1_600_300_800));
        assert_eq!(parse_store_date("17 Sep, 2020"), Some(1_600_300_800));
        assert_eq!(parse_store_date("Q1 2027"), None);
        assert_eq!(parse_store_date("Coming soon"), None);
        assert_eq!(parse_store_date("2027"), None);
    }

    #[test]
    fn reads_epic_timestamps() {
        assert_eq!(
            parse_iso8601_utc("2020-09-17T16:30:00.000Z"),
            Some(1_600_360_200)
        );
        assert_eq!(parse_iso8601_utc("2020-09-17T25:00:00.000Z"), None);
        assert_eq!(parse_iso8601_utc("yesterday"), None);
    }
}
