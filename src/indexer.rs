//! Background maintenance of the per-channel text indexes the user has enabled.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use crate::{
    access,
    domain::{Cancellation, ErrorKind, IndexDocument, TraceError},
    eventlog,
    storage::{IndexLimits, SearchIndex},
};

/// Pause between incremental updates of the enabled channels.
const SYNC_INTERVAL: Duration = Duration::from_secs(60);
/// Events per transaction, which also sets the pace of progress notifications.
const COMMIT_SIZE: usize = 512;
const EXTENSION: &str = ".db";
/// An empty file with this extension keeps an index without updating or searching it.
const DISABLED: &str = ".off";

/// Location and bounds of the local indexes.
#[derive(Clone, Debug)]
pub struct IndexConfig {
    /// Directory with one database per enabled channel.
    pub directory: PathBuf,
    /// Bounds for each database.
    pub limits: IndexLimits,
    /// Whether indexes are read and written. They stay untouched otherwise.
    pub enabled: bool,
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
            // Name of the application until 0.1.0-rc.1. Another one would lose preferences and indexes.
            directory: base.join("WinTrace").join("index"),
            limits: IndexLimits {
                max_events: number("WINTRACE_INDEX_MAX_EVENTS").unwrap_or(default.max_events),
                max_bytes: megabytes("WINTRACE_INDEX_MAX_MB").unwrap_or(default.max_bytes),
                cache_bytes: megabytes("WINTRACE_INDEX_CACHE_MB").unwrap_or(default.cache_bytes),
            },
            // The directory belongs to the user, whose other programs can replace it.
            enabled: !access::is_elevated(),
        }
    }

    pub(crate) fn path(&self, channel: &str) -> PathBuf {
        self.directory.join(encode(channel) + EXTENSION)
    }

    fn marker(&self, channel: &str) -> PathBuf {
        self.directory.join(encode(channel) + DISABLED)
    }

    /// Adds up the database and its auxiliary files.
    fn bytes(&self, channel: &str) -> u64 {
        files(&self.path(channel))
            .filter_map(|path| Some(fs::metadata(path).ok()?.len()))
            .sum()
    }

    /// Lists the channels that have a database, which is what enables them.
    fn channels(&self) -> Vec<String> {
        if !self.enabled {
            return Vec::new();
        }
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
    /// The user paused the index. Its data is kept, but not updated or searched.
    Disabled,
}

impl IndexState {
    /// Reports whether a search can read this index, even if it is incomplete.
    pub fn searchable(self) -> bool {
        !matches!(self, Self::Disabled | Self::Syncing(0))
    }
}

/// How much of a selection of channels a text search can read.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IndexCoverage {
    /// Channels that a search reads.
    pub searchable: usize,
    /// Channels with an update pending or running.
    pub syncing: usize,
    /// Channels without an active index.
    pub missing: usize,
}

/// One channel's index as shown to the user.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexStatus {
    /// Channel name.
    pub channel: String,
    /// Progress of its updates.
    pub state: IndexState,
    /// Size of its files, including temporary ones, at the last check.
    pub bytes: u64,
}

#[derive(Default)]
struct Queue {
    channels: HashMap<String, IndexState>,
    bytes: HashMap<String, u64>,
    removals: Vec<String>,
    running: Option<(String, Cancellation)>,
    requested: bool,
    closed: bool,
}

impl Queue {
    fn stop(&self, channel: &str) {
        if let Some((running, cancel)) = &self.running
            && running == channel
        {
            cancel.cancel();
        }
    }
}

struct Shared {
    config: IndexConfig,
    queue: Mutex<Queue>,
    changed: Condvar,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// The directory exists with its own permissions.
    prepared: AtomicBool,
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
            .map(|channel| {
                let state = if config.marker(&channel).exists() {
                    IndexState::Disabled
                } else {
                    IndexState::Syncing(0)
                };
                (channel, state)
            })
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
            prepared: AtomicBool::new(false),
        });
        let worker = shared.clone();
        thread::Builder::new()
            .name("rustyevents-index".into())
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

    pub(crate) fn coverage<'a>(
        &self,
        channels: impl IntoIterator<Item = &'a str>,
    ) -> IndexCoverage {
        let queue = self.0.queue.lock().unwrap();
        let mut coverage = IndexCoverage::default();
        for channel in channels {
            match queue.channels.get(channel) {
                None | Some(IndexState::Disabled) => coverage.missing += 1,
                Some(state) => {
                    coverage.searchable += usize::from(state.searchable());
                    coverage.syncing += usize::from(matches!(state, IndexState::Syncing(_)));
                }
            }
        }
        coverage
    }

    /// Lists the channels that a text search can read.
    pub(crate) fn searchable(&self) -> HashSet<String> {
        let queue = self.0.queue.lock().unwrap();
        let ready = queue
            .channels
            .iter()
            .filter(|(_, state)| state.searchable());
        ready.map(|(channel, _)| channel.clone()).collect()
    }

    pub(crate) fn statuses(&self) -> Vec<IndexStatus> {
        let queue = self.0.queue.lock().unwrap();
        let mut statuses: Vec<_> = queue
            .channels
            .iter()
            .map(|(channel, state)| IndexStatus {
                channel: channel.clone(),
                state: *state,
                bytes: queue.bytes.get(channel).copied().unwrap_or_default(),
            })
            .collect();
        drop(queue);
        statuses.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then(a.channel.cmp(&b.channel)));
        statuses
    }

    /// Pauses an index and keeps its files.
    pub(crate) fn disable(&self, channel: &str) {
        let mut queue = self.0.queue.lock().unwrap();
        if let Some(state) = queue.channels.get_mut(channel) {
            *state = IndexState::Disabled;
        }
        queue.stop(channel);
        queue.requested = true;
        self.0.changed.notify_one();
    }

    pub(crate) fn enable(&self, channel: String) {
        if !self.0.config.enabled {
            return;
        }
        let mut queue = self.0.queue.lock().unwrap();
        let state = queue
            .channels
            .entry(channel)
            .or_insert(IndexState::Syncing(0));
        if matches!(state, IndexState::Disabled | IndexState::Failed(_)) {
            *state = IndexState::Syncing(0);
        }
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
        queue.bytes.remove(channel);
        queue.stop(channel);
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
        // Record count and oldest record of each channel when its index was last complete.
        let mut unchanged = HashMap::new();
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
                unchanged.remove(&channel);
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
                let bytes = self.config.bytes(&channel);
                let state = {
                    let mut queue = self.queue.lock().unwrap();
                    if queue.closed {
                        return;
                    }
                    let Some(state) = queue.channels.get(&channel).copied() else {
                        continue;
                    };
                    queue.bytes.insert(channel.clone(), bytes);
                    if state != IndexState::Disabled {
                        queue.running = Some((channel.clone(), cancel.clone()));
                    }
                    state
                };
                // The marker follows the state here, away from the lock and the UI thread.
                let marker = self.config.marker(&channel);
                // A channel can become restricted at any time, also while its index is
                // paused or up to date. The update then deletes the data.
                let restricted = matches!(eventlog::allows_index(&channel), Ok(false));
                if state == IndexState::Disabled && !restricted {
                    if bytes > 0
                        && !marker.exists()
                        && let Err(error) = fs::write(&marker, [])
                    {
                        tracing::warn!(code = error.raw_os_error(), "index marker failed");
                    }
                    continue;
                }
                let _ = fs::remove_file(marker);
                let extent = eventlog::extent(&channel).ok();
                if let IndexState::Ready(count) | IndexState::Syncing(count) = state
                    && count > 0
                    && !restricted
                    && extent.is_some()
                    && unchanged.get(&channel) == extent.as_ref()
                {
                    self.queue.lock().unwrap().running = None;
                    self.publish(&channel, IndexState::Ready(count));
                    continue;
                }
                let result = self.update(&channel, &cancel);
                let bytes = self.config.bytes(&channel);
                {
                    let mut queue = self.queue.lock().unwrap();
                    queue.running = None;
                    if queue.channels.contains_key(&channel) {
                        queue.bytes.insert(channel.clone(), bytes);
                    }
                }
                unchanged.remove(&channel);
                match result {
                    Ok(count) => {
                        self.publish(&channel, IndexState::Ready(count));
                        if let Some(extent) = extent {
                            unchanged.insert(channel, extent);
                        }
                    }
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
            Some(current) if *current != state && *current != IndexState::Disabled => {
                *current = state;
                true
            }
            _ => false,
        };
        if changed {
            (self.wake)();
        }
    }

    fn prepare_directory(&self) -> Result<(), TraceError> {
        if self.prepared.load(Ordering::Relaxed) && self.config.directory.exists() {
            return Ok(());
        }
        let failed = |operation, hresult| TraceError {
            kind: ErrorKind::Storage,
            operation,
            hresult,
            context: "unable to prepare the index directory",
        };
        fs::create_dir_all(&self.config.directory)
            .map_err(|error| failed("create_dir_all", error.raw_os_error()))?;
        // Restricting first means that no database exists with inherited permissions.
        access::restrict_to_user(&self.config.directory)
            .map_err(|error| failed("SetNamedSecurityInfoW", Some(error.code().0)))?;
        self.prepared.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn update(&self, channel: &str, cancel: &Cancellation) -> Result<u64, TraceError> {
        let limits = self.config.limits;
        if !eventlog::allows_index(channel)? {
            // Also covers an index made before this rule or before the channel was restricted.
            if let Err(error) = delete(&self.config.path(channel)) {
                tracing::warn!(code = error.raw_os_error(), "index deletion failed");
            }
            return Err(TraceError {
                kind: ErrorKind::IndexForbidden,
                operation: "allows_index",
                hresult: None,
                context: "the channel is not readable by every interactive user",
            });
        }
        self.prepare_directory()?;
        // Opening the channel first avoids creating an index the user cannot read.
        let (records, oldest) = eventlog::extent(channel)?;
        let mut index = SearchIndex::create(&self.config.path(channel), channel.into(), limits)?;
        // Deleting first frees space for the new events.
        let oldest = if records == 0 { u64::MAX } else { oldest };
        index.prune(oldest, limits.max_events)?;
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

/// The database last, so that the channel stays listed until everything else is gone.
fn files(database: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["-wal", "-shm", ""].into_iter().map(move |suffix| {
        let mut path = OsString::from(database);
        path.push(suffix);
        path.into()
    })
}

fn delete(database: &Path) -> io::Result<()> {
    for path in files(database).chain([database.with_extension(&DISABLED[1..])]) {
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
