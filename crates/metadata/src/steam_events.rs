//! Steam's announced sales and fests, from the calendar Valve publishes for
//! developers. Events run from 10 in the morning to 10 in the morning,
//! Pacific time. An event without a full date, or a cancelled one, is left out.

use patina_core::dates::{SECONDS_PER_DAY, civil_from_unix, days_from_civil};

use crate::dates::{parse_store_date, unix_date};
use crate::{MetadataError, Result, check_status, strip_html, year_in};

pub const EVENTS_URL: &str =
    "https://partner.steamgames.com/doc/marketing/upcoming_events?l=english";
const STARTS_AT_PACIFIC_HOUR: i64 = 10;
/// Pacific time is eight hours behind UTC, seven in summer.
const WINTER_OFFSET_HOURS: i64 = 8;
const SUMMER_OFFSET_HOURS: i64 = 7;
const SECONDS_PER_HOUR: i64 = 3_600;
/// The longest sale runs under three weeks; more is a misread date.
const LONGEST_EVENT_SECONDS: i64 = 31 * SECONDS_PER_DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Sale,
    Fest,
    NextFest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnouncedEvent {
    /// `Winter Sale 2026`, `Rhythm Fest`.
    pub title: String,
    pub kind: EventKind,
    pub starts_at: i64,
    pub ends_at: i64,
}

/// Year, month and day.
type Day = (i64, u32, u32);

/// The same calendar as read on 2026-12-23 from `EVENTS_URL`, for when it
/// cannot be reached. Days are the first and the last, Pacific time.
const PUBLISHED: &[(&str, EventKind, Day, Day)] = &[
    (
        "Winter Sale 2026",
        EventKind::Sale,
        (2026, 12, 17),
        (2027, 1, 4),
    ),
    (
        "Desktop Companion Fest",
        EventKind::Fest,
        (2027, 1, 14),
        (2027, 1, 18),
    ),
    (
        "Shop Keeper Fest",
        EventKind::Fest,
        (2027, 1, 25),
        (2027, 2, 1),
    ),
    ("Sheep Fest", EventKind::Fest, (2027, 2, 4), (2027, 2, 8)),
    (
        "Couch Co-Op Fest",
        EventKind::Fest,
        (2027, 2, 8),
        (2027, 2, 15),
    ),
    ("Rhythm Fest", EventKind::Fest, (2027, 3, 8), (2027, 3, 15)),
    (
        "Spring Sale 2027",
        EventKind::Sale,
        (2027, 3, 18),
        (2027, 3, 25),
    ),
    (
        "Dinos vs. Robots Fest",
        EventKind::Fest,
        (2027, 3, 29),
        (2027, 4, 5),
    ),
    ("Racing Fest", EventKind::Fest, (2027, 4, 12), (2027, 4, 19)),
    ("Witch Fest", EventKind::Fest, (2027, 4, 22), (2027, 4, 26)),
    (
        "Fighting Fest",
        EventKind::Fest,
        (2027, 4, 26),
        (2027, 5, 3),
    ),
    (
        "Real-Time Strategy Fest",
        EventKind::Fest,
        (2027, 5, 10),
        (2027, 5, 17),
    ),
    (
        "Mountaineering Fest",
        EventKind::Fest,
        (2027, 5, 31),
        (2027, 6, 3),
    ),
    (
        "Next Fest",
        EventKind::NextFest,
        (2027, 6, 14),
        (2027, 6, 21),
    ),
    (
        "Summer Sale 2027",
        EventKind::Sale,
        (2027, 6, 24),
        (2027, 7, 8),
    ),
];

pub async fn fetch_events(http: &reqwest::Client) -> Result<String> {
    let response = check_status(http.get(EVENTS_URL).send().await?)?;
    Ok(response.text().await?)
}

pub fn published_events() -> Vec<AnnouncedEvent> {
    let day = |(year, month, day): (i64, u32, u32)| unix_date(year, month, day);
    PUBLISHED
        .iter()
        .filter_map(|(title, kind, first, last)| event(title, *kind, day(*first)?, day(*last)?))
        .collect()
}

/// An event from its first and last day, at midnight UTC.
fn event(title: &str, kind: EventKind, first: i64, last: i64) -> Option<AnnouncedEvent> {
    let (starts_at, ends_at) = (at_ten_pacific(first), at_ten_pacific(last));
    let is_plausible = ends_at > starts_at && ends_at - starts_at <= LONGEST_EVENT_SECONDS;
    (is_plausible && !title.is_empty()).then(|| AnnouncedEvent {
        title: title.to_owned(),
        kind,
        starts_at,
        ends_at,
    })
}

/// Summer time in the United States: from the second Sunday of March to the
/// first Sunday of November.
fn is_pacific_summer(day: i64) -> bool {
    let (year, _, _) = civil_from_unix(day);
    // 1970-01-01 was a Thursday, so day 3 was the first Sunday.
    let first_sunday_from = |days: i64| days + (3 - days).rem_euclid(7);
    let starts = first_sunday_from(days_from_civil(year, 3, 8));
    let ends = first_sunday_from(days_from_civil(year, 11, 1));
    (starts..ends).contains(&day.div_euclid(SECONDS_PER_DAY))
}

fn at_ten_pacific(day: i64) -> i64 {
    let offset = if is_pacific_summer(day) {
        SUMMER_OFFSET_HOURS
    } else {
        WINTER_OFFSET_HOURS
    };
    day + (STARTS_AT_PACIFIC_HOUR + offset) * SECONDS_PER_HOUR
}

/// The events of the calendar page, soonest first.
pub fn parse_events(page: &str) -> Result<Vec<AnnouncedEvent>> {
    let mut events = Vec::new();
    // Every section starts with a heading: a dated sale, a dated Next Fest,
    // or "2027 Fests" with a table of that year's themes under it.
    for section in page.split("<h2").skip(1) {
        let Some((heading, body)) = section.split_once("</h2>") else {
            continue;
        };
        let heading = strip_html(&format!("<h2{heading}"));
        if let Some(year) = heading.strip_suffix(" Fests").and_then(year_in) {
            events.extend(table_events(body, year));
        } else {
            events.extend(heading_event(&heading));
        }
    }
    if events.is_empty() {
        return Err(MetadataError::Format(
            "no events in the calendar".to_owned(),
        ));
    }
    events.sort_by_key(|event| event.starts_at);
    Ok(events)
}

/// `Winter Sale 2026 | 17 December, 2026 - 4 January, 2027`.
fn heading_event(heading: &str) -> Option<AnnouncedEvent> {
    let mut parts = heading.split('|').map(str::trim);
    let (title, dates) = (parts.next()?, parts.next()?);
    let is_cancelled = heading.to_lowercase().contains("cancel");
    let kind = if title.starts_with("Next Fest") {
        EventKind::NextFest
    } else if title.contains(" Sale") {
        EventKind::Sale
    } else {
        return None;
    };
    if is_cancelled {
        return None;
    }
    let (first, last) = dates.split_once(" - ")?;
    let (first, last) = date_range(first, last, year_in(last)?)?;
    event(title, kind, first, last)
}

/// Rows of `<td>Jan 14<br>Jan 18</td><td>Desktop Companion Fest</td>`.
fn table_events(table: &str, year: i32) -> Vec<AnnouncedEvent> {
    table
        .split("<tr>")
        .skip(1)
        .filter_map(|row| {
            let mut cells = row
                .split("<td>")
                .skip(1)
                .filter_map(|cell| cell.split("</td>").next());
            let (first, last) = cells.next()?.split_once("<br>")?;
            let title = strip_html(cells.next()?);
            if row.to_lowercase().contains("cancel") {
                return None;
            }
            let (first, last) = date_range(&strip_html(first), &strip_html(last), year)?;
            event(&title, EventKind::Fest, first, last)
        })
        .collect()
}

/// Two dates written short: the first may lack its year, the last its month.
fn date_range(first: &str, last: &str, year: i32) -> Option<(i64, i64)> {
    let month = first.split_whitespace().find(|word| {
        word.chars()
            .next()
            .is_some_and(|character| character.is_alphabetic())
    });
    let has_month = |text: &str| text.chars().any(char::is_alphabetic);
    let last = match month {
        Some(month) if !has_month(last) => format!("{month} {last}"),
        _ => last.to_owned(),
    };
    let dated = |text: &str, year: i32| {
        let text = match year_in(text) {
            Some(_) => text.to_owned(),
            None => format!("{text}, {year}"),
        };
        parse_store_date(&text)
    };
    let last = dated(&last, year)?;
    let mut start = dated(first, year)?;
    // `Dec 28 - Jan 4, 2027` begins the year before.
    if start > last {
        start = dated(first, year - 1)?;
    }
    Some((start, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured on 2026-12-23 and shortened.
    const PAGE: &str = r##"<h2 class="bb_section"><a name="1"></a>Seasonal Sales</h2>Four times a year.
<h2 class="bb_subsection"><a name="1"></a><strong>Winter Sale 2026</strong> | 17 December, 2026 - 4 January, 2027</h2>
<h2 class="bb_subsection"><strong>Summer Sale 2027</strong> | 24 June, 2027 - 8 July, 2027</h2>
<h2 class="bb_subsection"><strong>Autumn Sale 2027</strong> | TBD</h2><h2 class="bb_section">Black Friday 2026</h2>From November 26th.
<h2 class="bb_subsection"><a name="4"></a><strong>2027 Fests</strong></h2><table><tr><th>Event Dates</th><th>Theme</th></tr><tr><td>Jan 25<br>Feb 1</td><td>Shop Keeper Fest</td><td><a href="x">Registration details</a></td></tr><tr><td>TBD</td><td>Mystery Fest</td></tr></table>
<h2><u>2027</u></h2><h2>Next Fest | February 22 - March 1, 2027 | CANCELLED</h2><h2><a name="8"></a>Next Fest | June 14 - 21, 2027</h2>"##;

    #[test]
    fn reads_dated_events_only() {
        let events = parse_events(PAGE).unwrap();
        let titles: Vec<&str> = events.iter().map(|event| event.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Winter Sale 2026",
                "Shop Keeper Fest",
                "Next Fest",
                "Summer Sale 2027"
            ]
        );
        // Steam's own discounts of this sale end at this second.
        assert_eq!(events[0].ends_at, 1_799_085_600);
        assert_eq!(events[2].kind, EventKind::NextFest);
        assert_eq!(events[2].ends_at - events[2].starts_at, 7 * SECONDS_PER_DAY);
        assert!(parse_events("<html>Sign in</html>").is_err());
    }

    #[test]
    fn the_saved_calendar_matches_the_page() {
        let published = published_events();
        assert_eq!(published.len(), PUBLISHED.len());
        for event in parse_events(PAGE).unwrap() {
            assert!(published.contains(&event), "{event:?}");
        }
    }

    #[test]
    fn follows_summer_time_and_the_turn_of_the_year() {
        let day = |year, month, day| unix_date(year, month, day).unwrap();
        assert!(!is_pacific_summer(day(2027, 3, 13)));
        assert!(is_pacific_summer(day(2027, 3, 14)));
        assert!(is_pacific_summer(day(2027, 11, 6)));
        assert!(!is_pacific_summer(day(2027, 11, 7)));
        assert_eq!(
            date_range("Dec 28", "Jan 4, 2027", 2027),
            Some((day(2026, 12, 28), day(2027, 1, 4)))
        );
    }
}
