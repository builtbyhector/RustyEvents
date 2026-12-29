//! Data exchanged between the event source, application and presentation.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One log entry's system properties, independent of its formatted message.
///
/// A record ID is scoped to its channel and can be reused after the log is
/// cleared externally.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventSummary {
    /// Channel or file that was queried. Its events can name another channel in their XML.
    pub channel: Arc<str>,
    /// Record number within the channel.
    pub record_id: u64,
    /// Event identifier assigned by the publisher.
    pub event_id: u16,
    /// Publisher name as stored in the event.
    pub provider: Box<str>,
    /// Native severity level. Zero and an absent level are distinct.
    pub level: Option<u8>,
    /// Task category assigned by the publisher, or zero without one.
    pub task: u16,
    /// UTC timestamp if the event supplies one.
    pub time: Option<EventTime>,
    /// Computer name as stored in the event.
    pub computer: Box<str>,
}

/// Purpose that the manifest of a provider gives to a channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChannelKind {
    /// Problems with a known solution. Includes the classic logs.
    Admin,
    /// Regular activity of a component.
    Operational,
    /// High-volume tracing, usually disabled.
    Analytic,
    /// Diagnostics for the developers of the provider.
    Debug,
}

impl ChannelKind {
    /// Windows writes the channel straight to a trace file, without subscriptions.
    pub fn is_direct(self) -> bool {
        matches!(self, Self::Analytic | Self::Debug)
    }
}

/// One event prepared for the local text index.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexDocument {
    /// Properties used for structured filters and for identifying the live event.
    pub summary: EventSummary,
    /// Formatted message, or the event's data values if no message is available.
    pub text: String,
}

/// Windows FILETIME and its UTC calendar representation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EventTime {
    ticks: u64,
    calendar: [u16; 6],
}

const TICKS_PER_SECOND: u64 = 10_000_000;
const SECONDS_PER_DAY: u64 = 86_400;
/// Days from 0000-03-01, the origin of the proleptic Gregorian algorithms below, to 1601-01-01.
const FILETIME_EPOCH_DAYS: u64 = 584_694;

impl EventTime {
    /// Converts 100 ns ticks since 1601-01-01 UTC. Values outside the signed range are rejected.
    pub fn from_filetime(ticks: u64) -> Option<Self> {
        i64::try_from(ticks).ok()?;
        let seconds = ticks / TICKS_PER_SECOND;
        let days = seconds / SECONDS_PER_DAY + FILETIME_EPOCH_DAYS;
        // Years start in March here, so the leap day is the last day of the 400-year cycle.
        let day_of_era = days % 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = (shifted_month + 2) % 12 + 1;
        let year = days / 146_097 * 400 + year_of_era + u64::from(month <= 2);
        let second = seconds % SECONDS_PER_DAY;
        Some(Self {
            ticks,
            calendar: [
                year,
                month,
                day,
                second / 3_600,
                second / 60 % 60,
                second % 60,
            ]
            .map(|field| field as u16),
        })
    }

    /// Parses `YYYY-MM-DD`, optionally followed by `HH:MM` or `HH:MM:SS`, as UTC.
    ///
    /// Returns the first instant of the stated day, minute or second and the
    /// first instant after it, so either one can bound a half-open range.
    pub fn parse_span(text: &str) -> Option<(Self, Self)> {
        let mut parts = text.trim().splitn(2, [' ', 'T']);
        let fields = |part: &str, separator| {
            part.split(separator)
                .map(|field| field.parse::<u16>().ok())
                .collect::<Option<Vec<_>>>()
        };
        let [year, month, day] = fields(parts.next()?, '-')?.try_into().ok()?;
        let clock = parts
            .next()
            .map_or(Some(vec![]), |part| fields(part, ':'))?;
        let (hour, minute, second, unit) = match clock[..] {
            [] => (0, 0, 0, SECONDS_PER_DAY),
            [hour, minute] => (hour, minute, 0, 60),
            [hour, minute, second] => (hour, minute, second, 1),
            _ => return None,
        };
        let start = Self::from_calendar([year, month, day, hour, minute, second])?;
        Some(start).zip(Self::from_filetime(start.ticks + unit * TICKS_PER_SECOND))
    }

    /// Converts a year, month, day, hour, minute and second. Dates that do not exist are rejected.
    pub fn from_calendar(calendar: [u16; 6]) -> Option<Self> {
        let [year, month, day, hour, minute, second] = calendar;
        if year < 1601 || !(1..=12).contains(&month) || day == 0 {
            return None;
        }
        let [y, m, d] = [year, month, day].map(u64::from);
        let y = y - u64::from(m <= 2);
        let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        let days = 365 * y + y / 4 - y / 100 + y / 400 + day_of_year;
        let seconds = days.checked_sub(FILETIME_EPOCH_DAYS)? * SECONDS_PER_DAY
            + u64::from(hour) * 3_600
            + u64::from(minute) * 60
            + u64::from(second);
        let start = Self::from_filetime(seconds.checked_mul(TICKS_PER_SECOND)?)?;
        // Out-of-range fields such as February 30 or 25:00 roll over and no longer match.
        (start.calendar == calendar).then_some(start)
    }

    /// Year, month, day, hour, minute and second in UTC.
    pub fn calendar(self) -> [u16; 6] {
        self.calendar
    }

    /// Returns the original 100 ns ticks since 1601-01-01 UTC.
    pub fn filetime(self) -> u64 {
        self.ticks
    }
}

impl fmt::Display for EventTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [year, month, day, hour, minute, second] = self.calendar;
        write!(
            f,
            "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
        )
    }
}

/// Conjunctive predicates applied to the complete channel.
///
/// Windows evaluates the structured predicates. A text predicate selects the
/// local index, which applies the same structured predicates.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EventFilter {
    /// Exact event identifier when specified.
    pub event_id: Option<u16>,
    /// Exact Windows Event Log level when specified.
    pub level: Option<u8>,
    /// Complete publisher name, compared without case.
    pub provider: Option<String>,
    /// Complete computer name, compared without case.
    pub computer: Option<String>,
    /// Earliest creation time, inclusive.
    pub from: Option<EventTime>,
    /// Latest creation time, exclusive.
    pub until: Option<EventTime>,
    /// Words that must all occur in the message. Supports `"exact phrases"` and `prefix*`.
    pub text: Option<String>,
}

/// Detail sections are independent so the XML remains usable if formatting fails.
#[derive(Debug)]
pub struct EventDetail {
    /// Message resolved from native provider resources, or the failure reason.
    pub message: Result<String, TraceError>,
    /// Full native event XML, or the failure reason.
    pub xml: Result<String, TraceError>,
}

/// Stable categories for responding to failures across application layers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    /// The current Windows token does not have the requested access.
    AccessDenied,
    /// The channel is absent.
    ChannelNotFound,
    /// Windows rejected the query or its direction.
    InvalidQuery,
    /// The record disappeared or changed while it was being viewed.
    LogChanged,
    /// The caller stopped the operation.
    Cancelled,
    /// The native operation timed out.
    TimedOut,
    /// The platform returned an unexpected data shape.
    InvalidData,
    /// Resources needed to format the message could not be resolved.
    MessageUnavailable,
    /// An error was reported by a Windows API.
    Native,
    /// The search has no words to look for.
    InvalidSearch,
    /// An index would expose the channel to more readers than Windows does.
    IndexForbidden,
    /// The channel has no index that can answer a text search yet.
    NotIndexed,
    /// The destination of an export could not be written.
    Export,
    /// The local index could not be read or written.
    Storage,
    /// The local index reached its configured size limit.
    StorageFull,
    /// An application worker could not start or disconnected.
    Worker,
}

/// A failure with stable classification and its original native status, if any.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TraceError {
    /// Category usable by the UI and by tests.
    pub kind: ErrorKind,
    /// Originating API or application operation.
    pub operation: &'static str,
    /// HRESULT reported by the Windows bindings.
    pub hresult: Option<i32>,
    /// Static context suitable for local diagnostics.
    pub context: &'static str,
}

impl fmt::Display for TraceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:?}): {}", self.operation, self.kind, self.context)?;
        if let Some(code) = self.hresult {
            write!(f, " [0x{:08X}]", code as u32)?;
        }
        Ok(())
    }
}

impl std::error::Error for TraceError {}

/// A cloneable, one-way cancellation signal for cooperative operations.
#[derive(Clone, Debug, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    /// Signals cancellation to all clones. Repeated calls have the same effect.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Reports whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Returns a structured cancellation error if the signal was set.
    pub fn check(&self) -> Result<(), TraceError> {
        if self.is_cancelled() {
            return Err(TraceError {
                kind: ErrorKind::Cancelled,
                operation: "cancel",
                hresult: None,
                context: "operation cancelled",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_conversion_and_parsing_agree_on_calendar_edges() {
        for (text, ticks) in [
            ("1601-01-01 00:00:00", 0),
            ("1970-01-01 00:00:00", 116_444_736_000_000_000),
            ("2000-02-29 23:59:59", 125_963_423_990_000_000),
            ("2024-12-31 12:30:05", 133_801_218_050_000_000),
        ] {
            let time = EventTime::from_filetime(ticks).unwrap();
            assert_eq!(time.to_string(), text);
            assert_eq!(EventTime::parse_span(text).unwrap().0, time);
        }
        // Every day over more than one full leap cycle survives the round trip.
        for day in 0..200_000 {
            let time = EventTime::from_filetime(day * SECONDS_PER_DAY * TICKS_PER_SECOND).unwrap();
            assert_eq!(EventTime::parse_span(&time.to_string()).unwrap().0, time);
        }
        assert!(EventTime::from_filetime(u64::MAX).is_none());
        let (start, end) = EventTime::parse_span(" 2024-02-29 ").unwrap();
        assert_eq!(end.to_string(), "2024-03-01 00:00:00");
        assert_eq!(start.to_string(), "2024-02-29 00:00:00");
        let (_, end) = EventTime::parse_span("2024-02-29T10:59").unwrap();
        assert_eq!(end.to_string(), "2024-02-29 11:00:00");
        for bad in [
            "",
            "2024",
            "2023-02-29",
            "2024-13-01",
            "2024-01-00",
            "1600-12-31",
            "2024-01-01 24:00",
            "2024-01-01 10",
            "2024-01-01 10:60",
            "a-b-c",
            "65535-01-01",
        ] {
            assert!(EventTime::parse_span(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn cancellation_is_shared_but_independent_between_operations() {
        let signal = Cancellation::default();
        let clone = signal.clone();
        assert!(signal.check().is_ok());
        clone.cancel();
        assert_eq!(signal.check().unwrap_err().kind, ErrorKind::Cancelled);
        assert!(Cancellation::default().check().is_ok());
    }
}
