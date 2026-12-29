//! Dates as the user reads and writes them. Everything else works in UTC.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use rustyevents::{domain::EventTime, platform::TimeZone};

const TICKS_PER_SECOND: u64 = 10_000_000;
const DAY: i64 = 86_400;
/// Dates kept as text. A window shows about a hundred.
const MAX_SHOWN: usize = 4096;

/// A date ready to paint.
pub(super) struct Shown {
    pub(super) text: String,
    /// The same with its zone, which tells apart the two passes of a repeated hour.
    pub(super) zoned: String,
}

/// Translates between UTC and the zone chosen in the options.
pub(super) struct Clock {
    /// `None` shows UTC.
    zone: Option<TimeZone>,
    /// Painting repeats the same dates in every frame.
    shown: RefCell<HashMap<u64, Rc<Shown>>>,
}

impl Clock {
    pub(super) fn new(utc: bool) -> Self {
        Self::with(if utc { None } else { TimeZone::current() })
    }

    pub(super) fn with(zone: Option<TimeZone>) -> Self {
        Self {
            zone,
            shown: RefCell::default(),
        }
    }

    pub(super) fn is_local(&self) -> bool {
        self.zone.is_some()
    }

    pub(super) fn has_zone_of(&self, other: &Self) -> bool {
        self.zone == other.zone
    }

    /// Seconds to add to UTC at that instant.
    fn offset(&self, time: EventTime) -> i64 {
        // Windows rejects only the edges of the calendar, which stay in UTC.
        let offset = self.zone.as_ref().and_then(|zone| zone.offset(time));
        offset.unwrap_or(0)
    }

    pub(super) fn show(&self, time: EventTime) -> Rc<Shown> {
        let second = time.filetime() / TICKS_PER_SECOND;
        let mut shown = self.shown.borrow_mut();
        if let Some(shown) = shown.get(&second) {
            return shown.clone();
        }
        if shown.len() == MAX_SHOWN {
            shown.clear();
        }
        let offset = self.offset(time);
        let text = shift(time, offset).unwrap_or(time).to_string();
        let zoned = if self.is_local() {
            format!("{text} (UTC{})", offset_text(offset))
        } else {
            format!("{text} (UTC)")
        };
        let new = Rc::new(Shown { text, zoned });
        shown.insert(second, new.clone());
        new
    }

    /// Text for a filter that names exactly the second of an instant.
    pub(super) fn input(&self, time: EventTime) -> String {
        let offset = self.offset(time);
        let wall = shift(time, offset).unwrap_or(time);
        match self.instants(wall) {
            Some((first, last)) if first != last => format!("{wall} {}", offset_text(offset)),
            _ => wall.to_string(),
        }
    }

    /// Reads a date of this zone, or of the one that an offset like `+01:00` states.
    ///
    /// Returns the first instant of the day, minute or second and the first one after it.
    pub(super) fn parse(&self, text: &str) -> Option<(EventTime, EventTime)> {
        let (date, offset) = match text.trim().rsplit_once(' ') {
            Some((date, offset)) if offset.starts_with(['+', '-']) => {
                (date, Some(parse_offset(offset)?))
            }
            _ => (text, None),
        };
        // Until they are translated, these are readings of a wall clock.
        let (start, end) = EventTime::parse_span(date)?;
        match offset {
            Some(offset) => Some((shift(start, -offset)?, shift(end, -offset)?)),
            None => Some((self.instants(start)?.0, self.instants(end)?.1)),
        }
    }

    /// First and last instants at which a wall clock reaches a reading.
    ///
    /// They differ if the clock is set back over it. If it is set forward over it, both are
    /// the moment of the change.
    fn instants(&self, wall: EventTime) -> Option<(EventTime, EventTime)> {
        if self.zone.is_none() {
            return Some((wall, wall));
        }
        // No offset reaches a day, so these are the ones before and after a nearby change.
        let around = |seconds| self.offset(shift(wall, seconds).unwrap_or(wall));
        let (before, after) = (around(-DAY), around(DAY));
        let (first, last) = (shift(wall, -before)?, shift(wall, -after)?);
        match (self.offset(first) == before, self.offset(last) == after) {
            (true, true) => Some((first, last)),
            (true, false) => Some((first, first)),
            (false, true) => Some((last, last)),
            (false, false) => {
                // The change is between them, and `last` is the earlier one here.
                let [mut low, mut high] =
                    [last, first].map(|time| time.filetime() / TICKS_PER_SECOND);
                let at = |second| EventTime::from_filetime(second * TICKS_PER_SECOND);
                while high.saturating_sub(low) > 1 {
                    let middle = low.midpoint(high);
                    if self.offset(at(middle)?) == before {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                at(high).map(|change| (change, change))
            }
        }
    }
}

fn shift(time: EventTime, seconds: i64) -> Option<EventTime> {
    let ticks = seconds * TICKS_PER_SECOND as i64;
    EventTime::from_filetime(time.filetime().checked_add_signed(ticks)?)
}

fn offset_text(seconds: i64) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

fn parse_offset(text: &str) -> Option<i64> {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let (hours, minutes) = text[1..].split_once(':')?;
    let [hours, minutes] = [hours.parse::<u8>().ok()?, minutes.parse::<u8>().ok()?];
    (hours < 24 && minutes < 60).then(|| sign * (i64::from(hours) * 60 + i64::from(minutes)) * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(zone: &str) -> Clock {
        Clock::with(Some(TimeZone::named(zone).unwrap()))
    }

    fn utc(text: &str) -> EventTime {
        EventTime::parse_span(text).unwrap().0
    }

    fn span(clock: &Clock, text: &str) -> [String; 2] {
        let (start, end) = clock.parse(text).unwrap();
        [start.to_string(), end.to_string()]
    }

    #[test]
    fn dates_follow_the_rules_of_their_own_year() {
        let madrid = clock("Romance Standard Time");
        let shown = |clock: &Clock, text| clock.show(utc(text)).zoned.clone();
        for (time, expected) in [
            ("2026-01-15 12:00", "2026-01-15 13:00:00 (UTC+01:00)"),
            ("2026-07-15 12:00", "2026-07-15 14:00:00 (UTC+02:00)"),
            ("2026-03-29 00:59:59", "2026-03-29 01:59:59 (UTC+01:00)"),
            ("2026-03-29 01:00", "2026-03-29 03:00:00 (UTC+02:00)"),
            ("2026-10-25 00:30", "2026-10-25 02:30:00 (UTC+02:00)"),
            ("2026-10-25 01:30", "2026-10-25 02:30:00 (UTC+01:00)"),
            ("2025-12-31 23:30", "2026-01-01 00:30:00 (UTC+01:00)"),
        ] {
            assert_eq!(shown(&madrid, time), expected);
        }
        // The United States moved the change from April to March in 2007.
        let seattle = clock("Pacific Standard Time");
        assert!(shown(&seattle, "2006-03-20 12:00").ends_with("(UTC-08:00)"));
        assert!(shown(&seattle, "2008-03-20 12:00").ends_with("(UTC-07:00)"));
        assert!(shown(&clock("India Standard Time"), "2026-01-01").ends_with("(UTC+05:30)"));
        let none = Clock::new(true);
        assert_eq!(shown(&none, "2026-07-15"), "2026-07-15 00:00:00 (UTC)");
    }

    #[test]
    fn filters_cover_the_whole_local_interval() {
        let madrid = clock("Romance Standard Time");
        for (text, expected) in [
            ("2026-07-15", ["2026-07-14 22:00:00", "2026-07-15 22:00:00"]),
            // Days of 23 and 25 hours.
            ("2026-03-29", ["2026-03-28 23:00:00", "2026-03-29 22:00:00"]),
            ("2026-10-25", ["2026-10-24 22:00:00", "2026-10-25 23:00:00"]),
            // The hour that does not exist and the one that happens twice.
            (
                "2026-03-29 02:30",
                ["2026-03-29 01:00:00", "2026-03-29 01:00:00"],
            ),
            (
                "2026-10-25 02:30",
                ["2026-10-25 00:30:00", "2026-10-25 01:31:00"],
            ),
            (
                "2026-10-25 02:30 +01:00",
                ["2026-10-25 01:30:00", "2026-10-25 01:31:00"],
            ),
        ] {
            assert_eq!(span(&madrid, text), expected, "{text}");
        }
        // In Chile the skipped hour is the first one of the day.
        let santiago = clock("Pacific SA Standard Time");
        assert_eq!(span(&santiago, "2023-09-03")[0], "2023-09-03 04:00:00");
        assert_eq!(
            span(&Clock::new(true), "2026-03-29 02:30"),
            ["2026-03-29 02:30:00", "2026-03-29 02:31:00"]
        );
        for bad in ["2026-02-30", "2026-01-01 10:00 +25:00", "2026-01-01 +1", ""] {
            assert!(madrid.parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn every_generated_filter_names_its_exact_second() {
        for zone in [
            "Romance Standard Time",
            "Pacific Standard Time",
            "Pacific SA Standard Time",
            "Lord Howe Standard Time",
            "Samoa Standard Time",
            "Morocco Standard Time",
        ] {
            let clock = clock(zone);
            // Half hours of 2011, when Samoa skipped a day, and of 2026.
            for start in ["2011-01-01", "2026-01-01"] {
                let first = utc(start);
                for step in 0..2 * 24 * 366 {
                    let time = shift(first, step * 1800 + 7).unwrap();
                    let text = clock.input(time);
                    let expected = Some((time, shift(time, 1).unwrap()));
                    assert_eq!(clock.parse(&text), expected, "{zone} {text}");
                }
            }
        }
    }

    #[test]
    fn shown_dates_are_kept_within_a_limit() {
        let clock = clock("Romance Standard Time");
        let time = utc("2026-07-15");
        assert!(Rc::ptr_eq(&clock.show(time), &clock.show(time)));
        for second in 0..2 * MAX_SHOWN as i64 {
            clock.show(shift(time, second).unwrap());
        }
        assert!(clock.shown.borrow().len() <= MAX_SHOWN);
    }
}
