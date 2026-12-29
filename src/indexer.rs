//! Background maintenance of the per-channel text indexes the user has enabled.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

use crate::{
    domain::{Cancellation, ErrorKind, IndexDocument, TraceError},
    eventlog,
    storage::{IndexLimits, SearchIndex},
};

/// Pause between incremental updates of the enabled channels.
const SYNC_INTERVAL: Duration = Duration::from_secs(60);
/// Events per transaction, which also sets the pace of progress notifications.
const COMMIT_SIZE: usize = 512;
const EXTENSION: &str = ".db";

/// Location and bounds of the local indexes.
#[derive(Clone, Debug)]
pub struct IndexConfig {
    /// Directory with one database per enabled channel.
    pub directory: PathBuf,
    /// Bounds for each database.
    pub limits: IndexLimits,
}

impl IndexConfig {
    /// Uses the profile's local data directory and the optional
    /// `WINTRACE_INDEX_MAX_EVENTS`, `WINTRACE_INDEX_MAX_MB` and
    /// `WINTRACE_INDEX_CACHE_MB` variables. Invalid values keep the default.
    pub fn from_env() -> Self {
        let number = |name| {
            let value = std::env::var(name).ok()?;
            let parsed = value.parse::<u64>().ok().filter(|value| *value > 0);
            if parsed.is_none() {
                tracing::warn!(name, "ignoring invalid index limit");
            }
            parsed
        };
        let megabytes = |name| number(name).map(|value: u64| value.saturating_mul(1024 * 1024));
        let default = IndexLimits::default();
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        Self {
            directory: base.join("WinTrace").join("index"),
            limits: IndexLimits {
                max_events: number("WINTRACE_INDEX_MAX_EVENTS").unwrap_or(default.max_events),
                max_bytes: megabytes("WINTRACE_INDEX_MAX_MB").unwrap_or(default.max_bytes),
                cache_bytes: megabytes("WINTRACE_INDEX_CACHE_MB").unwrap_or(default.cache_bytes),
            },
        }
    }

    pub(crate) fn path(&self, channel: &str) -> PathBuf {
        self.directory.join(encode(channel) + EXTENSION)
    }

    /// Lists the channels that have a database, which is what enables them.
    fn channels(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.directory) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| decode(entry.ok()?.file_name().to_str()?.strip_suffix(EXTENSION)?))
            .collect()
    }
}

/// Channel names contain slashes and other characters that file names reject.
fn encode(channel: &str) -> String {
    channel
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn decode(name: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = name.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(if byte == b'%' {
            let digits = [rest.next()?, rest.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            byte
        });
    }
    String::from_utf8(bytes).ok()
}

/// Progress of one enabled channel's index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexState {
    /// An update is pending or running, with this many events already searchable.
    Syncing(u64),
    /// The index was up to date at its last check, with this many events.
    Ready(u64),
    /// The last update failed. Events indexed earlier remain searchable.
    Failed(TraceError),
}

#[derive(Default)]
struct Queue {
    channels: HashMap<String, IndexState>,
    removals: Vec<String>,
    running: Option<(String, Cancellation)>,
    requested: bool,
    closed: bool,
}

struct Shared {
    config: IndexConfig,
    queue: Mutex<Queue>,
    changed: Condvar,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// Owner of the indexing thread. Dropping it cancels the current update.
pub(crate) struct Indexer(Arc<Shared>);

impl Indexer {
    pub(crate) fn new(
        config: IndexConfig,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, TraceError> {
        let channels = config
            .channels()
            .into_iter()
            .map(|channel| (channel, IndexState::Syncing(0)))
            .collect();
        let shared = Arc::new(Shared {
            config,
            queue: Mutex::new(Queue {
                channels,
                requested: true,
                ..Default::default()
            }),
            changed: Condvar::new(),
            wake,
        });
        let worker = shared.clone();
        thread::Builder::new()
            .name("wintrace-index".into())
            .spawn(move || worker.run())
            .map_err(|_| TraceError {
                kind: ErrorKind::Worker,
                operation: "spawn",
                hresult: None,
                context: "unable to start index worker",
            })?;
        Ok(Self(shared))
    }

    pub(crate) fn config(&self) -> &IndexConfig {
        &self.0.config
    }

    pub(crate) fn state(&self, channel: &str) -> Option<IndexState> {
        self.0.queue.lock().unwrap().channels.get(channel).copied()
    }

    pub(crate) fn enable(&self, channel: String) {
        let mut queue = self.0.queue.lock().unwrap();
        queue
            .channels
            .entry(channel)
            .or_insert(IndexState::Syncing(0));
        queue.requested = true;
        self.0.changed.notify_one();
    }

    pub(crate) fn sync(&self) {
        let mut queue = self.0.queue.lock().unwrap();
        for state in queue.channels.values_mut() {
            if let IndexState::Ready(count) = *state {
                *state = IndexState::Syncing(count);
            }
        }
        queue.requested = true;
        self.0.changed.notify_one();
    }

    pub(crate) fn remove(&self, channel: &str) {
        let mut queue = self.0.queue.lock().unwrap();
        if queue.channels.remove(channel).is_some() {
            queue.removals.push(channel.to_owned());
        }
        if let Some((running, cancel)) = &queue.running
            && running == channel
        {
            cancel.cancel();
        }
        queue.requested = true;
        self.0.changed.notify_one();
    }
}

impl Drop for Indexer {
    fn drop(&mut self) {
        let mut queue = self.0.queue.lock().unwrap();
        queue.closed = true;
        if let Some((_, cancel)) = &queue.running {
            cancel.cancel();
        }
        self.0.changed.notify_one();
        // App shutdown never joins on the UI thread. An unfinished transaction rolls back.
    }
}

impl Shared {
    fn run(&self) {
        loop {
            let (removals, channels) = {
                let (mut queue, _) = self
                    .changed
                    .wait_timeout_while(self.queue.lock().unwrap(), SYNC_INTERVAL, |queue| {
                        !queue.closed && !queue.requested
                    })
                    .unwrap();
                if queue.closed {
                    return;
                }
                queue.requested = false;
                (
                    std::mem::take(&mut queue.removals),
                    queue.channels.keys().cloned().collect::<Vec<_>>(),
                )
            };
            for channel in removals {
                if let Err(error) = delete(&self.config.path(&channel)) {
                    tracing::warn!(code = error.raw_os_error(), "index deletion failed");
                    let error = TraceError {
                        kind: ErrorKind::Storage,
                        operation: "remove_file",
                        hresult: None,
                        context: "unable to delete the index",
                    };
                    // Listing the channel again lets the user see the failure and retry.
                    self.queue
                        .lock()
                        .unwrap()
                        .channels
                        .insert(channel, IndexState::Failed(error));
                }
                (self.wake)();
            }
            for channel in channels {
                let cancel = Cancellation::default();
                {
                    let mut queue = self.queue.lock().unwrap();
                    if queue.closed {
                        return;
                    }
                    if !queue.channels.contains_key(&channel) {
                        continue;
                    }
                    queue.running = Some((channel.clone(), cancel.clone()));
                }
                let result = self.update(&channel, &cancel);
                self.queue.lock().unwrap().running = None;
                match result {
                    Ok(count) => self.publish(&channel, IndexState::Ready(count)),
                    Err(error) if error.kind == ErrorKind::Cancelled => {}
                    Err(error) => {
                        tracing::warn!(%error, "index update failed");
                        self.publish(&channel, IndexState::Failed(error));
                    }
                }
            }
        }
    }

    /// Changes the state of a channel that is still enabled, waking the UI if it differs.
    fn publish(&self, channel: &str, state: IndexState) {
        let changed = match self.queue.lock().unwrap().channels.get_mut(channel) {
            Some(current) if *current != state => {
                *current = state;
                true
            }
            _ => false,
        };
        if changed {
            (self.wake)();
        }
    }

    fn update(&self, channel: &str, cancel: &Cancellation) -> Result<u64, TraceError> {
        let limits = self.config.limits;
        fs::create_dir_all(&self.config.directory).map_err(|error| {
            tracing::warn!(code = error.raw_os_error(), "index directory unavailable");
            TraceError {
                kind: ErrorKind::Storage,
                operation: "create_dir_all",
                hresult: None,
                context: "unable to create the index directory",
            }
        })?;
        // Opening the channel first avoids creating an index the user cannot read.
        let oldest = eventlog::oldest_record(channel, cancel)?;
        let mut index = SearchIndex::create(&self.config.path(channel), limits)?;
        // Deleting first frees space for the new events.
        index.prune(oldest.unwrap_or(u64::MAX), limits.max_events)?;
        let mut count = index.count()?;
        self.publish(channel, IndexState::Syncing(count));
        let mut anchor = index.newest()?;
        loop {
            let mut pending: Vec<IndexDocument> = Vec::with_capacity(COMMIT_SIZE);
            let found = eventlog::read_new(
                channel,
                anchor.as_ref(),
                limits.max_events,
                cancel,
                |documents| {
                    pending.extend(documents);
                    if pending.len() >= COMMIT_SIZE {
                        index.append(&pending)?;
                        count += pending.len() as u64;
                        pending.clear();
                        self.publish(channel, IndexState::Syncing(count));
                    }
                    Ok(())
                },
            )?;
            if found {
                index.append(&pending)?;
                break;
            }
            // The log was cleared or overwritten, so its record IDs name other events now.
            index.clear()?;
            count = 0;
            anchor = None;
        }
        index.prune(0, limits.max_events)?;
        index.count()
    }
}

fn delete(database: &Path) -> io::Result<()> {
    // Deleting the database last keeps the channel listed until everything else is gone.
    for suffix in ["-wal", "-shm", ""] {
        let mut path = OsString::from(database);
        path.push(suffix);
        let mut attempts = 0;
        loop {
            match fs::remove_file(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                // A cancelled search can take a moment to close its connection.
                Err(_) if attempts < 20 => {
                    attempts += 1;
                    thread::sleep(Duration::from_millis(50));
                }
                result => {
                    result?;
                    break;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names_survive_as_file_names() {
        for name in ["System", "Microsoft-Windows-Ntfs/Operational", "Año 50%.x"] {
            let encoded = encode(name);
            assert!(!encoded.contains(['/', '.', ' ']));
            assert_eq!(decode(&encoded).unwrap(), name);
        }
        assert_eq!(decode("bad%2"), None);
    }
}
