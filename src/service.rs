//! Background jobs and bounded result streams for the presentation layer.

use std::{
    collections::HashSet,
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    thread,
    time::Instant,
};

use crate::{
    analysis::{self, Analysis},
    domain::{Cancellation, ErrorKind, EventDetail, EventFilter, EventSummary, TraceError},
    eventlog::{self, Signal},
    indexer::{IndexConfig, IndexCoverage, IndexState, IndexStatus, Indexer},
    paging::{self, PageEdges, PageRequest, Publish, Source},
    storage::{SearchIndex, TextMatcher},
};

const OUTPUT_CAPACITY: usize = 2;
type Job = Box<dyn FnOnce() + Send>;
type Wake = Arc<dyn Fn() + Send + Sync>;

/// One operation's private result stream. Dropping it requests cancellation.
pub struct Request<T> {
    cancel: Cancellation,
    /// Wakes a worker that waits for something other than its output.
    signal: Option<Arc<Signal>>,
    results: Receiver<Result<T, TraceError>>,
}

impl<T> Request<T> {
    /// Polls without blocking. A terminal value or error precedes normal closure.
    pub fn try_recv(&self) -> Result<Result<T, TraceError>, TryRecvError> {
        self.results.try_recv()
    }
}

impl<T> Drop for Request<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(signal) = &self.signal {
            signal.set();
        }
    }
}

/// A local channel, as far as it is known.
#[derive(Clone, Debug)]
pub struct ChannelInfo {
    /// Name used in queries.
    pub name: Arc<str>,
    /// Records it holds, or `None` if the current permissions do not reveal it.
    pub records: Option<u64>,
    /// It can be read and admits a subscription to its new events.
    pub subscribable: bool,
    /// Its text can be indexed without exposing it to more readers.
    pub indexable: bool,
}

/// The local channels in alphabetical order.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// Every declared channel.
    pub channels: Vec<ChannelInfo>,
    /// The other properties have been requested for all of them.
    pub complete: bool,
}

/// Progress of a subscription to new events.
pub enum LiveUpdate {
    /// Events are being received, except from the channels listed here.
    Started(Vec<(Arc<str>, TraceError)>),
    /// New events, oldest first within each channel.
    Events(Vec<EventSummary>),
}

/// A progressively delivered page update.
pub enum PageUpdate {
    /// The next summaries, newest first.
    Batch(Vec<EventSummary>),
    /// Completes the page and provides available navigation cursors.
    Finished(PageEdges),
}

/// Read-only application service, with independent workers for each operation class.
///
/// The UI owns at most one active request of each class and drops a request
/// before replacing it. Each worker has room for one pending job.
pub struct EventService {
    catalog: Worker,
    pages: Worker,
    details: Worker,
    analyses: Worker,
    live: Worker,
    indexer: Indexer,
}

impl EventService {
    /// Starts workers. `wake` must be thread-safe and return promptly.
    ///
    /// Channels that already have an index in `config` are updated in the background.
    pub fn new(
        config: IndexConfig,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, TraceError> {
        let wake: Wake = Arc::new(wake);
        Ok(Self {
            catalog: Worker::new("wintrace-channels", wake.clone())?,
            pages: Worker::new("wintrace-pages", wake.clone())?,
            details: Worker::new("wintrace-details", wake.clone())?,
            analyses: Worker::new("wintrace-analysis", wake.clone())?,
            live: Worker::new("wintrace-live", wake.clone())?,
            indexer: Indexer::new(config, wake)?,
        })
    }

    /// Reports the index of a channel, or `None` if the user has not enabled it.
    pub fn index_state(&self, channel: &str) -> Option<IndexState> {
        self.indexer.state(channel)
    }

    /// Creates the channel's index in the background and keeps it updated.
    pub fn enable_index(&self, channel: impl Into<String>) {
        self.indexer.enable(channel.into());
    }

    /// Counts the channels whose index can answer a search now, those that are
    /// being updated and those without an active index.
    pub fn index_coverage<'a>(&self, channels: impl IntoIterator<Item = &'a str>) -> IndexCoverage {
        self.indexer.coverage(channels)
    }

    /// Lists every channel with an index, largest first.
    pub fn index_statuses(&self) -> Vec<IndexStatus> {
        self.indexer.statuses()
    }

    /// Stops updating and searching the channel's index, and keeps its data.
    pub fn disable_index(&self, channel: &str) {
        self.indexer.disable(channel);
    }

    /// Stops updating the channel's index and deletes its files.
    pub fn remove_index(&self, channel: &str) {
        self.indexer.remove(channel);
    }

    /// Requests an update of the enabled indexes without waiting for the next interval.
    pub fn sync_indexes(&self) {
        self.indexer.sync();
    }

    /// Requests the local channel catalog: first the names, then the number of records.
    pub fn channels(&self) -> Request<Catalog> {
        self.catalog.submit(|cancel, send| {
            let mut catalog = Catalog {
                channels: eventlog::enumerate_channels(cancel)?
                    .into_iter()
                    .map(|name| ChannelInfo {
                        name: name.into(),
                        records: None,
                        subscribable: false,
                        indexable: false,
                    })
                    .collect(),
                complete: false,
            };
            send(catalog.clone())?;
            for channel in &mut catalog.channels {
                cancel.check()?;
                let extent = eventlog::extent(&channel.name).ok();
                channel.records = extent.map(|(records, _)| records);
                if extent.is_some() {
                    channel.subscribable = eventlog::is_recorded(&channel.name).unwrap_or(false);
                    channel.indexable = eventlog::allows_index(&channel.name).unwrap_or(false);
                }
            }
            catalog.complete = true;
            send(catalog)
        })
    }

    /// Requests one bounded page with progressive delivery.
    ///
    /// A text filter reads the indexes. Other filters query Windows.
    pub fn page(&self, request: PageRequest) -> Request<PageUpdate> {
        let reader = self.reader(request.filter());
        self.pages.submit(move |cancel, send| {
            let started = Instant::now();
            let mut rows = 0;
            let fetch = |source: &Source, limit: usize, publish: Publish<'_>| {
                reader.fetch(source, limit, cancel, publish)
            };
            let edges = paging::read_page(&request, cancel, &fetch, &mut |batch| {
                rows += batch.len();
                send(PageUpdate::Batch(batch))
            })?;
            tracing::debug!(
                rows,
                channels = request.sources().len(),
                failures = edges.failures.len(),
                indexed = request.filter().text.is_some(),
                elapsed_ms = started.elapsed().as_millis(),
                "page loaded"
            );
            send(PageUpdate::Finished(edges))
        })
    }

    /// Requests the figures of every match of a query, regardless of its position.
    pub fn analyse(&self, request: &PageRequest) -> Request<Analysis> {
        let reader = self.reader(request.filter());
        let request = PageRequest::first(
            request
                .sources()
                .iter()
                .map(|source| source.channel.clone()),
            request.filter().clone(),
        );
        self.analyses.submit(move |cancel, send| {
            let started = Instant::now();
            let fetch = |source: &Source, limit: usize, publish: Publish<'_>| {
                reader.fetch(source, limit, cancel, publish)
            };
            analysis::analyse(&request, cancel, &fetch, send)?;
            tracing::debug!(
                elapsed_ms = started.elapsed().as_millis(),
                "analysis finished"
            );
            Ok(())
        })
    }

    /// Subscribes to the events that these channels receive from now on.
    ///
    /// Dropping the request ends the subscription. The worker sleeps while no
    /// events arrive. If the output is not read, the events wait in Windows.
    pub fn live(
        &self,
        channels: Vec<Arc<str>>,
        filter: EventFilter,
    ) -> Result<Request<LiveUpdate>, TraceError> {
        let signal = Arc::new(Signal::new()?);
        let waiting = signal.clone();
        let mut request = self.live.submit(move |cancel, send| {
            let mut matcher = filter.text.as_deref().map(TextMatcher::new).transpose()?;
            let send = std::cell::RefCell::new(send);
            eventlog::watch(
                &channels,
                &filter,
                matcher.is_some(),
                &waiting,
                cancel,
                |failures| (send.borrow_mut())(LiveUpdate::Started(failures)),
                |documents| {
                    let events = match &mut matcher {
                        Some(matcher) => matcher.retain(documents)?,
                        None => documents.into_iter().map(|item| item.summary).collect(),
                    };
                    if events.is_empty() {
                        return Ok(());
                    }
                    (send.borrow_mut())(LiveUpdate::Events(events))
                },
            )
        });
        request.signal = Some(signal);
        Ok(request)
    }

    fn reader(&self, filter: &EventFilter) -> Reader {
        Reader {
            config: self.indexer.config().clone(),
            searchable: filter.text.as_ref().map(|_| self.indexer.searchable()),
            filter: filter.clone(),
        }
    }

    /// Requests the details of a summary from its original channel.
    pub fn detail(&self, selected: EventSummary) -> Request<EventDetail> {
        self.details.submit(move |cancel, send| {
            let detail = eventlog::with_event(&selected, cancel, |view| {
                let message = view.message();
                cancel.check()?;
                let xml = view.xml();
                Ok(EventDetail { message, xml })
            })??;
            for error in [detail.message.as_ref().err(), detail.xml.as_ref().err()]
                .into_iter()
                .flatten()
            {
                tracing::debug!(%error, "event detail section unavailable");
            }
            send(detail)
        })
    }
}

/// Chooses where the events of a query come from.
struct Reader {
    config: IndexConfig,
    filter: EventFilter,
    /// Channels with an index, if the query searches text.
    searchable: Option<HashSet<String>>,
}

impl Reader {
    fn fetch(
        &self,
        source: &Source,
        limit: usize,
        cancel: &Cancellation,
        publish: Publish<'_>,
    ) -> Result<(), TraceError> {
        let Some(searchable) = &self.searchable else {
            return eventlog::read_source(source, &self.filter, limit, cancel, publish);
        };
        if !searchable.contains(&*source.channel) {
            return Err(TraceError {
                kind: ErrorKind::NotIndexed,
                operation: "search",
                hresult: None,
                context: "the channel has no index",
            });
        }
        let path = self.config.path(&source.channel);
        SearchIndex::open(&path, source.channel.clone(), self.config.limits)?.search(
            source.next,
            &self.filter,
            limit,
            cancel,
            publish,
        )
    }
}

#[derive(Default)]
struct Pending {
    job: Option<Job>,
    closed: bool,
}

#[derive(Default)]
struct Mailbox {
    pending: Mutex<Pending>,
    changed: Condvar,
}

struct Worker {
    mailbox: Arc<Mailbox>,
    wake: Wake,
}

impl Worker {
    fn new(name: &str, wake: Wake) -> Result<Self, TraceError> {
        let mailbox = Arc::new(Mailbox::default());
        let inbox = mailbox.clone();
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    let mut pending = inbox
                        .changed
                        .wait_while(inbox.pending.lock().unwrap(), |pending| {
                            !pending.closed && pending.job.is_none()
                        })
                        .unwrap();
                    if pending.closed {
                        break;
                    }
                    let job = pending.job.take().unwrap();
                    drop(pending);
                    job();
                }
            })
            .map_err(|_| TraceError {
                kind: ErrorKind::Worker,
                operation: "spawn",
                hresult: None,
                context: "unable to start application worker",
            })?;
        Ok(Self { mailbox, wake })
    }

    fn submit<T: Send + 'static>(
        &self,
        run: impl FnOnce(
            &Cancellation,
            &mut (dyn FnMut(T) -> Result<(), TraceError> + Send),
        ) -> Result<(), TraceError>
        + Send
        + 'static,
    ) -> Request<T> {
        let (sender, results) = sync_channel(OUTPUT_CAPACITY);
        let cancel = Cancellation::default();
        let job_cancel = cancel.clone();
        let wake = self.wake.clone();
        let job = Box::new(move || {
            if job_cancel.is_cancelled() {
                return;
            }
            let mut send = |value| {
                job_cancel.check()?;
                if sender.send(Ok(value)).is_err() {
                    job_cancel.cancel();
                    return job_cancel.check();
                }
                wake();
                Ok(())
            };
            if let Err(error) = run(&job_cancel, &mut send)
                && !job_cancel.is_cancelled()
            {
                tracing::warn!(%error, "event operation failed");
                if sender.send(Err(error)).is_ok() {
                    wake();
                }
            }
        });
        self.mailbox.pending.lock().unwrap().job = Some(job);
        self.mailbox.changed.notify_one();
        Request {
            cancel,
            signal: None,
            results,
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let mut pending = self.mailbox.pending.lock().unwrap();
        pending.closed = true;
        pending.job = None;
        self.mailbox.changed.notify_one();
        // A native call can still be returning. App shutdown never joins on the UI thread.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::channel, time::Duration};

    #[test]
    fn dropping_a_full_stream_releases_the_worker_for_the_next_request() {
        let worker = Worker::new("test-backpressure", Arc::new(|| {})).unwrap();
        let (sent, filled) = channel();
        let request = worker.submit(move |_, send| {
            send(1)?;
            send(2)?;
            sent.send(()).unwrap();
            send(3)
        });
        filled.recv_timeout(Duration::from_secs(3)).unwrap();
        drop(request);
        let replacement = worker.submit(|_, send| send(4));
        assert_eq!(
            replacement
                .results
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap(),
            4
        );
    }
}
