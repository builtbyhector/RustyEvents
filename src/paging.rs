//! Pages over one or several channels, merged by time.
//!
//! Each channel keeps its own record order. A page takes the newest head among
//! the channels until it is full, and its position is the next record of each
//! channel, so a later page costs the same at any depth.

use std::{
    cmp::Reverse,
    collections::VecDeque,
    num::NonZero,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use crate::domain::{Cancellation, ErrorKind, EventFilter, EventSummary, TraceError};

/// Maximum number of summaries delivered per page.
pub const PAGE_SIZE: usize = 512;
/// Maximum number of summaries per published batch.
pub const BATCH_SIZE: usize = 64;
/// More threads stop helping, because the Windows service evaluates the queries.
const MAX_THREADS: usize = 8;

/// The records of one channel or file that remain to be read, newest first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source {
    pub(crate) channel: Arc<str>,
    /// The first record to read, or `None` for the newest.
    pub(crate) next: Option<u64>,
    /// Matches already read, which position a file because its record numbers can repeat.
    pub(crate) skip: u64,
}

/// Where a page starts in each channel. Only valid for the traversal it came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PagePosition(Arc<[Source]>);

/// A query over some channels with typed predicates and a position.
#[derive(Clone, Debug)]
pub struct PageRequest {
    sources: Arc<[Source]>,
    filter: EventFilter,
}

impl PageRequest {
    /// Starts at the newest event of the given channels.
    pub fn first(
        channels: impl IntoIterator<Item = impl Into<Arc<str>>>,
        filter: EventFilter,
    ) -> Self {
        Self {
            sources: channels
                .into_iter()
                .map(|channel| Source {
                    channel: channel.into(),
                    next: None,
                    skip: 0,
                })
                .collect(),
            filter,
        }
    }

    /// Reads these channels and filter from a position returned for this traversal.
    pub fn resume(&self, position: &PagePosition) -> Self {
        Self {
            sources: position.0.clone(),
            filter: self.filter.clone(),
        }
    }

    /// Returns the predicates shared by every page of this traversal.
    pub fn filter(&self) -> &EventFilter {
        &self.filter
    }

    /// Returns the channels in the order given to the query.
    pub fn channels(&self) -> impl Iterator<Item = &Arc<str>> {
        self.sources.iter().map(|source| &source.channel)
    }

    pub(crate) fn sources(&self) -> &[Source] {
        &self.sources
    }
}

/// Outcome of a completed page.
#[derive(Clone, Debug, Default)]
pub struct PageEdges {
    /// Repeats this page, even after new events arrive.
    pub start: Option<PagePosition>,
    /// Starts with the closest older events.
    pub older: Option<PagePosition>,
    /// Channels that could not be read. The page holds the events of the others.
    pub failures: Vec<(Arc<str>, TraceError)>,
}

/// Receives summaries of one channel, newest first, in batches that are not empty.
pub type Publish<'a> = &'a mut dyn FnMut(Vec<EventSummary>) -> Result<(), TraceError>;
/// Reads up to a number of matching events from a source.
pub(crate) type Fetch<'a> =
    &'a (dyn Fn(&Source, usize, Publish<'_>) -> Result<(), TraceError> + Sync);

/// Reads at most one page and calls `publish` after each batch, newest first.
pub(crate) fn read_page(
    request: &PageRequest,
    cancel: &Cancellation,
    fetch: Fetch<'_>,
    publish: Publish<'_>,
) -> Result<PageEdges, TraceError> {
    read_up_to(PAGE_SIZE, request, cancel, fetch, publish)
}

/// Reads a page with a limit other than the one meant for the screen.
pub(crate) fn read_up_to(
    size: usize,
    request: &PageRequest,
    cancel: &Cancellation,
    fetch: Fetch<'_>,
    publish: Publish<'_>,
) -> Result<PageEdges, TraceError> {
    match request.sources() {
        [] => Ok(PageEdges::default()),
        [source] => read_single(size, source, fetch, publish),
        sources => read_merged(size, sources, cancel, fetch, publish),
    }
}

fn position(sources: Vec<Source>) -> Option<PagePosition> {
    (!sources.is_empty()).then(|| PagePosition(sources.into()))
}

fn read_single(
    size: usize,
    source: &Source,
    fetch: Fetch<'_>,
    publish: Publish<'_>,
) -> Result<PageEdges, TraceError> {
    let (mut first, mut older, mut total) = (None, None, 0);
    // One event beyond the page tells where the next one starts.
    fetch(source, size + 1, &mut |mut batch| {
        first.get_or_insert(batch[0].record_id);
        total += batch.len();
        if total > size {
            older = batch.pop().map(|event| event.record_id);
        }
        if batch.is_empty() {
            return Ok(());
        }
        publish(batch)
    })?;
    let at = |next: Option<u64>, read: usize| {
        next.and_then(|next| {
            position(vec![Source {
                channel: source.channel.clone(),
                next: Some(next),
                skip: source.skip + read as u64,
            }])
        })
    };
    Ok(PageEdges {
        start: at(first, 0),
        older: at(older, size),
        failures: Vec::new(),
    })
}

/// Events read ahead from one channel.
struct Stream {
    channel: Arc<str>,
    buffer: VecDeque<EventSummary>,
    /// Events to request the next time. It grows with the channel's share of the page.
    chunk: usize,
    /// Matches read before the head.
    skip: u64,
    exhausted: bool,
}

impl Stream {
    fn open(source: &Source, chunk: usize, fetch: Fetch<'_>) -> Result<Self, TraceError> {
        let mut buffer = VecDeque::with_capacity(chunk);
        fetch(source, chunk, &mut |batch| {
            buffer.extend(batch);
            Ok(())
        })?;
        Ok(Self {
            channel: source.channel.clone(),
            exhausted: buffer.len() < chunk,
            buffer,
            chunk: (chunk * 2).min(PAGE_SIZE),
            skip: source.skip,
        })
    }

    fn head(&self) -> Option<Source> {
        self.buffer.front().map(|event| Source {
            channel: self.channel.clone(),
            next: Some(event.record_id),
            skip: self.skip,
        })
    }

    /// Takes the head. The last buffered event stays as the start of the next read.
    fn pop(&mut self, fetch: Fetch<'_>) -> Result<Option<EventSummary>, TraceError> {
        if self.buffer.len() == 1
            && !self.exhausted
            && let Some(source) = self.head()
        {
            let refill = Self::open(&source, self.chunk, fetch)?;
            // Windows can overwrite the record in the meantime. The buffered copy is still valid.
            if refill.head() == Some(source) {
                *self = refill;
            } else {
                self.exhausted = true;
            }
        }
        let event = self.buffer.pop_front();
        self.skip += u64::from(event.is_some());
        Ok(event)
    }
}

fn read_merged(
    size: usize,
    sources: &[Source],
    cancel: &Cancellation,
    fetch: Fetch<'_>,
    publish: Publish<'_>,
) -> Result<PageEdges, TraceError> {
    let chunk = (PAGE_SIZE / sources.len()).clamp(16, 256);
    let mut streams = Vec::with_capacity(sources.len());
    let mut failures = Vec::new();
    let opened = parallel(sources, |source| {
        cancel.check()?;
        Stream::open(source, chunk, fetch)
    });
    for (source, stream) in sources.iter().zip(opened) {
        match stream {
            Ok(stream) if stream.buffer.is_empty() => {}
            Ok(stream) => streams.push(stream),
            Err(error) if error.kind == ErrorKind::Cancelled => return Err(error),
            Err(error) => failures.push((source.channel.clone(), error)),
        }
    }
    if failures.len() == sources.len() {
        return Err(failures[0].1);
    }
    let start = position(streams.iter().filter_map(Stream::head).collect());
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    for _ in 0..size {
        cancel.check()?;
        let newest = streams
            .iter_mut()
            .enumerate()
            .filter(|(_, stream)| !stream.buffer.is_empty())
            .max_by_key(|(index, stream)| {
                let time = stream.buffer[0].time.map(|time| time.filetime());
                // The channel order decides equal times, so that repeated reads agree.
                (time, Reverse(*index))
            });
        let Some((_, stream)) = newest else {
            break;
        };
        match stream.pop(fetch) {
            Ok(event) => batch.extend(event),
            Err(error) if error.kind == ErrorKind::Cancelled => return Err(error),
            Err(error) => {
                failures.push((stream.channel.clone(), error));
                stream.buffer.clear();
            }
        }
        if batch.len() == BATCH_SIZE {
            publish(std::mem::take(&mut batch))?;
        }
    }
    if !batch.is_empty() {
        publish(batch)?;
    }
    Ok(PageEdges {
        start,
        older: position(streams.iter().filter_map(Stream::head).collect()),
        failures,
    })
}

/// Applies `run` to every item on a few threads and returns the results in order.
pub(crate) fn parallel<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MAX_THREADS)
        .min(items.len());
    if threads <= 1 {
        return items.iter().map(run).collect();
    }
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(items.len()));
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    let result = run(item);
                    results.lock().unwrap().push((index, result));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_unstable_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::EventTime;

    fn event(channel: &Arc<str>, record_id: u64, seconds: u64) -> EventSummary {
        EventSummary {
            channel: channel.clone(),
            record_id,
            event_id: 1,
            provider: "Test".into(),
            level: None,
            task: 0,
            time: EventTime::from_filetime(seconds * 10_000_000),
            computer: "PC".into(),
        }
    }

    fn error(kind: ErrorKind) -> TraceError {
        TraceError {
            kind,
            operation: "test",
            hresult: None,
            context: "test",
        }
    }

    #[test]
    fn merged_pages_are_chronological_complete_and_repeatable() {
        // Very uneven channels, one that is empty and one that cannot be read.
        let names: Vec<Arc<str>> = ["busy", "sparse", "empty", "denied"]
            .map(Arc::from)
            .to_vec();
        let mut logs = [Vec::new(), Vec::new(), Vec::new()];
        for second in (1..=3000).rev() {
            let index = usize::from(second % 100 == 0);
            let id = if index == 0 { second } else { second / 100 };
            logs[index].push(event(&names[index], id, second));
        }
        let fetch = |source: &Source, limit: usize, publish: Publish<'_>| {
            let index = names
                .iter()
                .position(|name| *name == source.channel)
                .unwrap();
            let log = logs.get(index).ok_or(error(ErrorKind::AccessDenied))?;
            let events: Vec<_> = log
                .iter()
                .filter(|event| source.next.is_none_or(|next| event.record_id <= next))
                .take(limit)
                .cloned()
                .collect();
            for batch in events.chunks(BATCH_SIZE) {
                publish(batch.to_vec())?;
            }
            Ok(())
        };
        let cancel = Cancellation::default();
        let read = |request: &PageRequest| {
            let mut rows = Vec::new();
            let edges = read_page(request, &cancel, &fetch, &mut |batch| {
                assert!((1..=BATCH_SIZE).contains(&batch.len()));
                rows.extend(batch);
                Ok(())
            })
            .unwrap();
            (rows, edges)
        };
        let first = PageRequest::first(names.clone(), EventFilter::default());
        let (mut rows, mut edges) = read(&first);
        assert_eq!(rows.len(), PAGE_SIZE);
        assert_eq!(edges.failures.len(), 1);
        assert_eq!(&*edges.failures[0].0, "denied");
        assert_eq!(read(&first.resume(edges.start.as_ref().unwrap())).0, rows);
        while let Some(older) = edges.older {
            let request = first.resume(&older);
            let page;
            (page, edges) = read(&request);
            assert!(edges.failures.is_empty());
            assert_eq!(read(&first.resume(edges.start.as_ref().unwrap())).0, page);
            rows.extend(page);
        }
        let mut expected: Vec<_> = logs.concat();
        expected.sort_by_key(|event| Reverse(event.time.unwrap().filetime()));
        assert_eq!(rows, expected);

        let denied = PageRequest::first(["denied", "denied"], EventFilter::default());
        let result = read_page(&denied, &cancel, &fetch, &mut |_| Ok(()));
        assert_eq!(result.unwrap_err().kind, ErrorKind::AccessDenied);
        cancel.cancel();
        let result = read_page(&first, &cancel, &fetch, &mut |_| Ok(()));
        assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    }

    #[test]
    fn a_single_channel_ends_exactly_at_its_last_event() {
        let name: Arc<str> = "one".into();
        for (count, more) in [(0, false), (512, false), (513, true)] {
            let fetch = |_: &Source, limit: usize, publish: Publish<'_>| {
                let events: Vec<_> = (1..=count)
                    .rev()
                    .take(limit)
                    .map(|id| event(&name, id, id))
                    .collect();
                for batch in events.chunks(BATCH_SIZE) {
                    publish(batch.to_vec())?;
                }
                Ok(())
            };
            let mut rows = 0;
            let request = PageRequest::first([name.clone()], EventFilter::default());
            let edges = read_page(&request, &Cancellation::default(), &fetch, &mut |batch| {
                rows += batch.len();
                Ok(())
            })
            .unwrap();
            assert_eq!(rows as u64, count.min(512));
            assert_eq!(edges.older.is_some(), more);
        }
    }
}
