//! Background jobs and bounded result streams for the presentation layer.

use std::{
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    thread,
    time::Instant,
};

use crate::{
    domain::{Cancellation, ErrorKind, EventDetail, EventSummary, TraceError},
    eventlog::{self, PageEdges, PageRequest},
    indexer::{IndexConfig, IndexState, IndexStatus, Indexer},
    storage::SearchIndex,
};

const OUTPUT_CAPACITY: usize = 2;
type Job = Box<dyn FnOnce() + Send>;
type Wake = Arc<dyn Fn() + Send + Sync>;

/// One operation's private result stream. Dropping it requests cancellation.
pub struct Request<T> {
    cancel: Cancellation,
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
    }
}

/// A progressively delivered page update.
pub enum PageUpdate {
    /// The next summaries in native query order.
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

    /// Requests the local channel catalog.
    pub fn channels(&self) -> Request<Vec<String>> {
        self.catalog
            .submit(|cancel, send| send(eventlog::enumerate_channels(cancel)?))
    }

    /// Requests one bounded page with progressive delivery.
    ///
    /// A text filter reads the channel's index. Other filters query Windows.
    pub fn page(&self, request: PageRequest) -> Request<PageUpdate> {
        let config = self.indexer.config().clone();
        self.pages.submit(move |cancel, send| {
            let started = Instant::now();
            let mut rows = 0;
            let publish = |batch: Vec<EventSummary>| {
                rows += batch.len();
                send(PageUpdate::Batch(batch))
            };
            let indexed = request.filter().text.is_some();
            let edges = if indexed {
                SearchIndex::open(&config.path(request.channel()), config.limits)?
                    .search(&request, cancel, publish)?
            } else {
                eventlog::read_page(&request, cancel, publish)?
            };
            tracing::debug!(
                rows,
                indexed,
                elapsed_ms = started.elapsed().as_millis(),
                "page loaded"
            );
            send(PageUpdate::Finished(edges))
        })
    }

    /// Requests the details of a summary from its original channel.
    pub fn detail(&self, channel: String, selected: EventSummary) -> Request<EventDetail> {
        self.details.submit(move |cancel, send| {
            let detail = eventlog::with_event(&channel, &selected, cancel, |view| {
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
            &mut dyn FnMut(T) -> Result<(), TraceError>,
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
        Request { cancel, results }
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
