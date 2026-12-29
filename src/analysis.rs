//! Totals, repeated events and time distribution of every match of a query.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::{
    domain::{Cancellation, ErrorKind, EventSummary, EventTime, TraceError},
    paging::{Fetch, PageRequest, parallel},
};

/// Events examined before an analysis stops and reports that it is partial.
pub const MAX_EVENTS: u64 = 1_000_000;
/// Distinct groups kept. Events of later groups only count in the totals.
const MAX_GROUPS: usize = 20_000;
const MAX_SLICES: u64 = 2048;
const TICKS_PER_SECOND: u64 = 10_000_000;
const SNAPSHOT_INTERVAL: Duration = Duration::from_millis(250);

/// Properties shared by the occurrences of a repeated event.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct GroupKey {
    /// Channel that holds the events.
    pub channel: Arc<str>,
    /// Publisher name.
    pub provider: Box<str>,
    /// Event identifier.
    pub event_id: u16,
    /// Severity level.
    pub level: Option<u8>,
}

/// Extent of a repeated event within the query.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Occurrences {
    /// Number of events.
    pub count: u64,
    /// Earliest time among them.
    pub first: Option<EventTime>,
    /// Latest time among them.
    pub last: Option<EventTime>,
}

/// Event counts by severity: critical and error, warning, and the rest.
pub type SeverityCounts = [u64; 3];

/// Counts over time, in slices that widen as the covered period grows.
#[derive(Clone, Debug)]
struct Timeline {
    width: u64,
    slices: BTreeMap<u64, SeverityCounts>,
}

/// One interval of the timeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bar {
    /// Start of the interval, inclusive.
    pub start: EventTime,
    /// End of the interval, exclusive.
    pub end: EventTime,
    /// Events within it.
    pub counts: SeverityCounts,
}

impl Timeline {
    fn add(&mut self, time: EventTime, level: Option<u8>) {
        let severity = match level {
            Some(1 | 2) => 0,
            Some(3) => 1,
            _ => 2,
        };
        self.slices.entry(time.filetime() / self.width).or_default()[severity] += 1;
        while self
            .span()
            .is_some_and(|(first, last)| last - first >= MAX_SLICES)
        {
            self.width *= 2;
            for (slice, counts) in std::mem::take(&mut self.slices) {
                add_counts(self.slices.entry(slice / 2).or_default(), &counts);
            }
        }
    }

    fn span(&self) -> Option<(u64, u64)> {
        Some((
            *self.slices.first_key_value()?.0,
            *self.slices.last_key_value()?.0,
        ))
    }
}

fn add_counts(total: &mut SeverityCounts, counts: &SeverityCounts) {
    for (total, count) in total.iter_mut().zip(counts) {
        *total += count;
    }
}

/// Aggregates of the events examined so far.
#[derive(Clone, Debug)]
pub struct Analysis {
    /// Number of matching events.
    pub total: u64,
    /// Matching events by level.
    pub levels: BTreeMap<Option<u8>, u64>,
    /// Repeated events.
    pub groups: HashMap<GroupKey, Occurrences>,
    /// Every event was examined.
    pub complete: bool,
    /// The event limit was reached, so the figures are lower bounds.
    pub truncated: bool,
    timeline: Timeline,
    /// Newest record counted in each channel.
    newest: HashMap<Arc<str>, u64>,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            total: 0,
            levels: BTreeMap::new(),
            groups: HashMap::new(),
            complete: false,
            truncated: false,
            timeline: Timeline {
                width: TICKS_PER_SECOND,
                slices: BTreeMap::new(),
            },
            newest: HashMap::new(),
        }
    }
}

impl Analysis {
    /// Counts one event.
    pub fn add(&mut self, event: EventSummary) {
        self.total += 1;
        *self.levels.entry(event.level).or_default() += 1;
        if let Some(time) = event.time {
            self.timeline.add(time, event.level);
        }
        match self.newest.get_mut(&event.channel) {
            Some(newest) => *newest = event.record_id.max(*newest),
            None => {
                self.newest.insert(event.channel.clone(), event.record_id);
            }
        }
        let key = GroupKey {
            channel: event.channel,
            provider: event.provider,
            event_id: event.event_id,
            level: event.level,
        };
        if self.groups.len() >= MAX_GROUPS && !self.groups.contains_key(&key) {
            return;
        }
        let group = self.groups.entry(key).or_default();
        group.count += 1;
        if let Some(time) = event.time {
            let earlier = |other: &EventTime| other.filetime() <= time.filetime();
            group.first = group.first.filter(earlier).or(Some(time));
            group.last = group.last.filter(|last| !earlier(last)).or(Some(time));
        }
    }

    /// Reports whether an event of this query is already counted.
    pub fn includes(&self, event: &EventSummary) -> bool {
        self.newest
            .get(&event.channel)
            .is_some_and(|newest| event.record_id <= *newest)
    }

    /// Divides the covered period into at most `count` equal intervals.
    pub fn bars(&self, count: usize) -> Vec<Bar> {
        let Some((first, last)) = self.timeline.span().filter(|_| count > 0) else {
            return Vec::new();
        };
        let step = (last - first + 1).div_ceil(count as u64);
        let edge = |index: u64| {
            EventTime::from_filetime((first + index * step).saturating_mul(self.timeline.width))
        };
        let mut bars: Vec<_> = (0..=(last - first) / step)
            .filter_map(|index| {
                Some(Bar {
                    start: edge(index)?,
                    end: edge(index + 1)?,
                    counts: [0; 3],
                })
            })
            .collect();
        for (slice, counts) in &self.timeline.slices {
            if let Some(bar) = bars.get_mut(((slice - first) / step) as usize) {
                add_counts(&mut bar.counts, counts);
            }
        }
        bars
    }
}

/// Reads every match and publishes growing snapshots, ending with a final one.
///
/// Channels that cannot be read are skipped, as in the page of the same query.
pub(crate) fn analyse(
    request: &PageRequest,
    cancel: &Cancellation,
    fetch: Fetch<'_>,
    publish: &mut (dyn FnMut(Analysis) -> Result<(), TraceError> + Send),
) -> Result<(), TraceError> {
    let state = Mutex::new((Analysis::default(), Instant::now(), publish));
    let stopped = TraceError {
        kind: ErrorKind::Cancelled,
        operation: "analyse",
        hresult: None,
        context: "event limit reached",
    };
    let results = parallel(request.sources(), |source| {
        fetch(source, usize::MAX, &mut |batch| {
            cancel.check()?;
            let mut state = state.lock().unwrap();
            let (analysis, published, publish) = &mut *state;
            for event in batch {
                if analysis.total == MAX_EVENTS {
                    analysis.truncated = true;
                    return Err(stopped);
                }
                analysis.add(event);
            }
            if published.elapsed() >= SNAPSHOT_INTERVAL {
                publish(analysis.clone())?;
                *published = Instant::now();
            }
            Ok(())
        })
    });
    cancel.check()?;
    let (mut analysis, _, publish) = state.into_inner().unwrap();
    // A channel that failed halfway leaves its figures incomplete.
    analysis.truncated |= results
        .iter()
        .flat_map(|result| result.as_ref().err())
        .any(|error| error.kind == ErrorKind::TimedOut || error.kind == ErrorKind::LogChanged);
    analysis.complete = true;
    publish(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::EventFilter,
        paging::{Publish, Source},
    };

    fn event(channel: &str, id: u64, level: u8, seconds: u64) -> EventSummary {
        EventSummary {
            channel: channel.into(),
            record_id: id,
            event_id: (id % 2) as u16,
            provider: "Test".into(),
            level: Some(level),
            task: 0,
            time: EventTime::from_filetime(seconds * TICKS_PER_SECOND),
            computer: "PC".into(),
        }
    }

    #[test]
    fn figures_agree_with_the_events_of_every_channel() {
        let fetch = |source: &Source, _: usize, publish: Publish<'_>| {
            let level = if &*source.channel == "a" { 2 } else { 4 };
            for id in (1..=1000).rev() {
                publish(vec![event(&source.channel, id, level, id * 3600)])?;
            }
            Ok(())
        };
        let request = PageRequest::first(["a", "b"], EventFilter::default());
        let mut last = None;
        analyse(
            &request,
            &Cancellation::default(),
            &fetch,
            &mut |analysis| {
                last = Some(analysis);
                Ok(())
            },
        )
        .unwrap();
        let analysis = last.unwrap();
        assert!(analysis.complete && !analysis.truncated);
        assert_eq!(analysis.total, 2000);
        assert_eq!(analysis.levels[&Some(2)], 1000);
        assert_eq!(analysis.groups.len(), 4);
        let odd = analysis.groups[&GroupKey {
            channel: "a".into(),
            provider: "Test".into(),
            event_id: 1,
            level: Some(2),
        }];
        assert_eq!(odd.count, 500);
        assert_eq!(odd.first.unwrap().filetime(), 3600 * TICKS_PER_SECOND);
        assert_eq!(odd.last.unwrap().filetime(), 999 * 3600 * TICKS_PER_SECOND);
        assert!(analysis.includes(&event("a", 1000, 2, 0)));
        assert!(!analysis.includes(&event("a", 1001, 2, 0)));
        assert!(!analysis.includes(&event("c", 1, 2, 0)));

        let bars = analysis.bars(60);
        assert!((2..=60).contains(&bars.len()));
        assert!(bars.windows(2).all(|pair| pair[0].end == pair[1].start));
        let mut counts = [0; 3];
        for bar in &bars {
            add_counts(&mut counts, &bar.counts);
        }
        assert_eq!(counts, [1000, 0, 1000]);
        assert!(bars[0].start.filetime() <= 3600 * TICKS_PER_SECOND);
        assert!(bars.last().unwrap().end.filetime() > 1000 * 3600 * TICKS_PER_SECOND);
        assert!(Analysis::default().bars(60).is_empty());
    }
}
