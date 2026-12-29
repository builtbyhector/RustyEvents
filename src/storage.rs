//! Persistent text index of one channel, stored in one SQLite file.
//!
//! The file holds the summaries and an inverted word index. Message text is
//! tokenized and discarded, so details always come from the live channel.

use std::{path::Path, sync::Arc};

use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Row, config::DbConfig, params,
};

use crate::{
    domain::{
        Cancellation, ErrorKind, EventFilter, EventSummary, EventTime, IndexDocument, TraceError,
    },
    paging::{BATCH_SIZE, Publish},
};

const SCHEMA_VERSION: i64 = 2;
const PAGE_BYTES: u64 = 4096;
/// SQLite instructions between cancellation checks.
const PROGRESS_STEPS: i32 = 1000;
const SCHEMA: &str = "
    DROP TABLE IF EXISTS search;
    DROP TABLE IF EXISTS events;
    DROP TABLE IF EXISTS names;
    CREATE TABLE names(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
    CREATE TABLE events(
        id INTEGER PRIMARY KEY, event_id INTEGER NOT NULL, level INTEGER, time INTEGER,
        provider INTEGER NOT NULL, computer INTEGER NOT NULL, task INTEGER NOT NULL);
    CREATE VIRTUAL TABLE search USING fts5(
        message, facets, content='', contentless_delete=1,
        tokenize='unicode61 remove_diacritics 2');
    PRAGMA user_version = 2;";
/// Same tokenizer as `SCHEMA`, so live and indexed searches accept the same events.
const MATCHER_SCHEMA: &str = "
    PRAGMA temp_store = MEMORY;
    CREATE VIRTUAL TABLE search USING fts5(
        message, tokenize='unicode61 remove_diacritics 2');";
const COLUMNS: &str =
    "events.id, events.event_id, p.name, events.level, events.time, c.name, events.task";
const NAMES: &str = "CROSS JOIN names p ON p.id = events.provider
    CROSS JOIN names c ON c.id = events.computer";

/// Bounds for the index of each channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndexLimits {
    /// Newest events to keep.
    pub max_events: u64,
    /// Maximum database size in bytes, without its temporary write-ahead log.
    pub max_bytes: u64,
    /// Memory for the page cache of each open connection, in bytes.
    pub cache_bytes: u64,
}

impl Default for IndexLimits {
    fn default() -> Self {
        Self {
            max_events: 1_000_000,
            max_bytes: 1024 * 1024 * 1024,
            cache_bytes: 8 * 1024 * 1024,
        }
    }
}

/// An open index. Record IDs of its channel identify the events.
pub struct SearchIndex {
    channel: Arc<str>,
    connection: Connection,
}

impl SearchIndex {
    /// Opens the index for writing. Creates it, or empties it if its format is obsolete.
    pub fn create(path: &Path, channel: Arc<str>, limits: IndexLimits) -> Result<Self, TraceError> {
        let mut index = Self::connect(path, channel, limits, OpenFlags::SQLITE_OPEN_CREATE)?;
        index
            .connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(storage)?;
        if index.version()? != SCHEMA_VERSION {
            index.clear()?;
        }
        Ok(index)
    }

    /// Opens an existing index for searching.
    pub fn open(path: &Path, channel: Arc<str>, limits: IndexLimits) -> Result<Self, TraceError> {
        let index = Self::connect(path, channel, limits, OpenFlags::empty())?;
        if index.version()? != SCHEMA_VERSION {
            return Err(error(ErrorKind::Storage, "index format is not current"));
        }
        Ok(index)
    }

    fn connect(
        path: &Path,
        channel: Arc<str>,
        limits: IndexLimits,
        extra: OpenFlags,
    ) -> Result<Self, TraceError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | extra;
        let connection = Connection::open_with_flags(path, flags).map_err(storage)?;
        // The file is data. Its schema must not run functions or bypass the FTS5 tables.
        for (option, value) in [
            (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
            (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        ] {
            connection.set_db_config(option, value).map_err(storage)?;
        }
        connection
            .execute_batch(&format!(
                "PRAGMA page_size = {PAGE_BYTES}; PRAGMA cache_size = -{};
                 PRAGMA max_page_count = {}; PRAGMA temp_store = MEMORY;
                 PRAGMA secure_delete = ON;",
                limits.cache_bytes / 1024,
                (limits.max_bytes / PAGE_BYTES).clamp(1, u64::from(u32::MAX - 1)),
            ))
            .map_err(storage)?;
        Ok(Self {
            channel,
            connection,
        })
    }

    fn version(&self) -> Result<i64, TraceError> {
        self.connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(storage)
    }

    /// Discards all events in one transaction.
    pub fn clear(&mut self) -> Result<(), TraceError> {
        let transaction = self.connection.transaction().map_err(storage)?;
        transaction.execute_batch(SCHEMA).map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    /// Returns the number of indexed events.
    pub fn count(&self) -> Result<u64, TraceError> {
        self.connection
            .query_row("SELECT count(*) FROM events", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|count| count as u64)
            .map_err(storage)
    }

    /// Returns the newest indexed event, where the next incremental read continues.
    pub fn newest(&self) -> Result<Option<EventSummary>, TraceError> {
        self.connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM events {NAMES} ORDER BY events.id DESC LIMIT 1"),
                [],
                |row| self.summary(row),
            )
            .optional()
            .map_err(storage)
    }

    /// Adds events in ascending record order, atomically. Known records are skipped.
    pub fn append(&mut self, documents: &[IndexDocument]) -> Result<(), TraceError> {
        // Taking the write lock first keeps the newest record valid if two viewers index at once.
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let run = || {
            let mut newest: i64 =
                transaction.query_row("SELECT coalesce(max(id), -1) FROM events", [], |row| {
                    row.get(0)
                })?;
            let mut add_name =
                transaction.prepare_cached("INSERT OR IGNORE INTO names(name) VALUES (?1)")?;
            let mut find_name =
                transaction.prepare_cached("SELECT id FROM names WHERE name = ?1")?;
            let mut add_event = transaction
                .prepare_cached("INSERT INTO events VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            let mut add_text = transaction
                .prepare_cached("INSERT INTO search(rowid, message, facets) VALUES (?1, ?2, ?3)")?;
            for IndexDocument { summary, text } in documents {
                let id = summary.record_id as i64;
                if id <= newest {
                    continue;
                }
                newest = id;
                let mut name = |name: &str| {
                    if let Some(id) = find_name
                        .query_row([name], |row| row.get::<_, i64>(0))
                        .optional()?
                    {
                        return Ok(id);
                    }
                    add_name.execute([name])?;
                    Ok::<_, rusqlite::Error>(transaction.last_insert_rowid())
                };
                let (provider, computer) = (name(&summary.provider)?, name(&summary.computer)?);
                add_event.execute(params![
                    id,
                    summary.event_id,
                    summary.level,
                    summary.time.map(|time| time.filetime() as i64),
                    provider,
                    computer,
                    summary.task
                ])?;
                let mut facets = format!("e{} p{provider} c{computer}", summary.event_id);
                if let Some(level) = summary.level {
                    facets.push_str(&format!(" l{level}"));
                }
                add_text.execute(params![id, text, facets])?;
            }
            Ok(())
        };
        run().map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    /// Removes events older than `oldest` and those beyond the newest `max_events`.
    pub fn prune(&mut self, oldest: u64, max_events: u64) -> Result<(), TraceError> {
        let transaction = self.connection.transaction().map_err(storage)?;
        let run = || {
            let excess: Option<i64> = transaction
                .query_row(
                    "SELECT id FROM events ORDER BY id DESC LIMIT 1 OFFSET ?1",
                    [i64::try_from(max_events).unwrap_or(i64::MAX)],
                    |row| row.get(0),
                )
                .optional()?;
            let first = i64::try_from(oldest)
                .unwrap_or(i64::MAX)
                .max(excess.map_or(0, |id| id + 1));
            transaction.execute(
                "DELETE FROM search WHERE rowid IN (SELECT id FROM events WHERE id < ?1)",
                [first],
            )?;
            transaction.execute("DELETE FROM events WHERE id < ?1", [first])
        };
        run().map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    /// Reads up to `limit` matches, with the order and batches of the native query.
    ///
    /// Newest-first order lets SQLite stop at the limit. Ranking by relevance
    /// would have to score every match before returning the first.
    pub fn search(
        &self,
        next: Option<u64>,
        filter: &EventFilter,
        limit: usize,
        cancel: &Cancellation,
        publish: Publish<'_>,
    ) -> Result<(), TraceError> {
        cancel.check()?;
        let signal = cancel.clone();
        self.connection
            .progress_handler(PROGRESS_STEPS, Some(move || signal.is_cancelled()))
            .map_err(storage)?;
        let failed = |error| cancel.check().err().unwrap_or_else(|| storage(error));
        let Some(expression) = self.expression(filter)? else {
            return Ok(());
        };
        let Some((low, high)) = self.record_range(next, filter).map_err(failed)? else {
            return Ok(());
        };
        // CROSS JOIN keeps the word index as the outer loop, already in record order.
        let sql = format!(
            "SELECT {COLUMNS} FROM search CROSS JOIN events ON events.id = search.rowid {NAMES}
             WHERE search MATCH ?1 AND search.rowid BETWEEN ?2 AND ?3
               AND (?4 IS NULL OR events.time >= ?4) AND (?5 IS NULL OR events.time < ?5)
             ORDER BY search.rowid DESC LIMIT ?6"
        );
        let mut statement = self.connection.prepare(&sql).map_err(failed)?;
        let mut rows = statement
            .query(params![
                expression,
                low,
                high,
                filter.from.map(|time| time.filetime() as i64),
                filter.until.map(|time| time.filetime() as i64),
                i64::try_from(limit).unwrap_or(i64::MAX),
            ])
            .map_err(failed)?;
        let mut batch = Vec::with_capacity(BATCH_SIZE);
        while let Some(row) = rows.next().map_err(failed)? {
            batch.push(self.summary(row).map_err(storage)?);
            if batch.len() == BATCH_SIZE {
                publish(std::mem::replace(
                    &mut batch,
                    Vec::with_capacity(BATCH_SIZE),
                ))?;
            }
        }
        if batch.is_empty() {
            Ok(())
        } else {
            publish(batch)
        }
    }

    fn summary(&self, row: &Row<'_>) -> rusqlite::Result<EventSummary> {
        Ok(EventSummary {
            channel: self.channel.clone(),
            record_id: row.get::<_, i64>(0)? as u64,
            event_id: row.get(1)?,
            provider: row.get(2)?,
            level: row.get(3)?,
            time: row
                .get::<_, Option<i64>>(4)?
                .and_then(|ticks| EventTime::from_filetime(ticks as u64)),
            computer: row.get(5)?,
            task: row.get(6)?,
        })
    }

    /// Combines the words with facet tokens, so rare facets narrow common words.
    fn expression(&self, filter: &EventFilter) -> Result<Option<String>, TraceError> {
        let mut expression = message_expression(filter.text.as_deref().unwrap_or_default())?;
        let mut facets = Vec::new();
        facets.extend(filter.event_id.map(|id| format!("e{id}")));
        facets.extend(filter.level.map(|level| format!("l{level}")));
        for (prefix, name) in [('p', &filter.provider), ('c', &filter.computer)] {
            let Some(name) = name else { continue };
            // Windows compares these names without case, and a log can hold several spellings.
            let mut statement = self
                .connection
                .prepare("SELECT id FROM names WHERE name = ?1 COLLATE NOCASE")
                .map_err(storage)?;
            let ids = statement
                .query_map([name], |row| row.get::<_, i64>(0))
                .and_then(|ids| {
                    ids.map(|id| id.map(|id| format!("{prefix}{id}")))
                        .collect::<Result<Vec<_>, _>>()
                })
                .map_err(storage)?;
            if ids.is_empty() {
                return Ok(None);
            }
            facets.push(format!("({})", ids.join(" OR ")));
        }
        if !facets.is_empty() {
            expression.push_str(&format!(" AND facets : ({})", facets.join(" AND ")));
        }
        Ok(Some(expression))
    }

    /// Bounds the scan to the records inside the time filter.
    ///
    /// Clock changes can disorder times, so this only bounds the scan and each
    /// row is still checked. Record order needs no additional index: each walk
    /// ends at the first match, after the records that the search will skip.
    fn record_range(
        &self,
        next: Option<u64>,
        filter: &EventFilter,
    ) -> rusqlite::Result<Option<(i64, i64)>> {
        let edge = |time: EventTime, sql| {
            self.connection
                .query_row(sql, [time.filetime() as i64], |row| row.get::<_, i64>(0))
                .optional()
        };
        let mut low = 0;
        let mut high = next
            .and_then(|id| i64::try_from(id).ok())
            .unwrap_or(i64::MAX);
        if let Some(from) = filter.from {
            let sql = "SELECT id FROM events WHERE time >= ?1 ORDER BY id LIMIT 1";
            let Some(first) = edge(from, sql)? else {
                return Ok(None);
            };
            low = first;
        }
        if let Some(until) = filter.until {
            let sql = "SELECT id FROM events WHERE time < ?1 ORDER BY id DESC LIMIT 1";
            let Some(last) = edge(until, sql)? else {
                return Ok(None);
            };
            high = high.min(last);
        }
        Ok(Some((low, high)))
    }
}

/// Translates user input to FTS5. Quoting every word leaves no operators to the user.
fn match_words(input: &str) -> Option<String> {
    let mut words = Vec::new();
    // Odd segments lie between quotation marks. An unclosed one extends to the end.
    for (index, segment) in input.split('"').enumerate() {
        let phrase = index % 2 == 1;
        let parts: Vec<_> = if phrase {
            vec![segment]
        } else {
            segment.split_whitespace().collect()
        };
        for part in parts {
            if part.contains(char::is_alphanumeric) {
                let prefix = if !phrase && part.ends_with('*') {
                    "*"
                } else {
                    ""
                };
                words.push(format!("\"{}\"{prefix}", part.replace('\0', " ")));
            }
        }
    }
    (!words.is_empty()).then(|| words.join(" AND "))
}

fn message_expression(text: &str) -> Result<String, TraceError> {
    match_words(text)
        .map(|words| format!("message : ({words})"))
        .ok_or_else(|| error(ErrorKind::InvalidSearch, "search has no words"))
}

/// Applies a text search to events that are not indexed, in memory.
pub(crate) struct TextMatcher {
    connection: Connection,
    expression: String,
}

impl TextMatcher {
    pub(crate) fn new(text: &str) -> Result<Self, TraceError> {
        let connection = Connection::open_in_memory().map_err(storage)?;
        connection.execute_batch(MATCHER_SCHEMA).map_err(storage)?;
        Ok(Self {
            connection,
            expression: message_expression(text)?,
        })
    }

    /// Returns the matching events in their original order.
    pub(crate) fn retain(
        &mut self,
        documents: Vec<IndexDocument>,
    ) -> Result<Vec<EventSummary>, TraceError> {
        // Rolling back discards the messages, so nothing accumulates.
        let transaction = self.connection.transaction().map_err(storage)?;
        let run = || {
            let mut insert =
                transaction.prepare_cached("INSERT INTO search(rowid, message) VALUES (?1, ?2)")?;
            for (index, document) in documents.iter().enumerate() {
                insert.execute(params![index as i64, document.text])?;
            }
            transaction
                .prepare_cached("SELECT rowid FROM search WHERE search MATCH ?1 ORDER BY rowid")?
                .query_map([&self.expression], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()
        };
        let matches = run().map_err(storage)?;
        transaction.rollback().map_err(storage)?;
        Ok(documents
            .into_iter()
            .enumerate()
            .filter(|(index, _)| matches.binary_search(&(*index as i64)).is_ok())
            .map(|(_, document)| document.summary)
            .collect())
    }
}

fn error(kind: ErrorKind, context: &'static str) -> TraceError {
    TraceError {
        kind,
        operation: "SQLite",
        hresult: None,
        context,
    }
}

fn storage(source: rusqlite::Error) -> TraceError {
    // The code is safe to log. SQLite's message could quote indexed content.
    let code = source.sqlite_error().map(|error| error.extended_code);
    tracing::warn!(?code, "index operation failed");
    match source.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => error(ErrorKind::StorageFull, "index size limit or disk full"),
        _ => error(ErrorKind::Storage, "index operation failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paging::{self, PAGE_SIZE, PageEdges, PageRequest, Source};
    use std::path::PathBuf;

    struct TempIndex(PathBuf);

    impl TempIndex {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("rustyevents-{}-{name}.db", std::process::id()));
            Self(path)
        }

        fn create(&self, limits: IndexLimits) -> SearchIndex {
            SearchIndex::create(&self.0, "Test".into(), limits).unwrap()
        }
    }

    impl Drop for TempIndex {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut path = self.0.clone().into_os_string();
                path.push(suffix);
                let _ = std::fs::remove_file(path);
            }
        }
    }

    fn document(id: u64, text: &str) -> IndexDocument {
        IndexDocument {
            summary: EventSummary {
                channel: "Test".into(),
                record_id: id,
                event_id: (id % 7) as u16,
                provider: if id.is_multiple_of(2) {
                    "Even"
                } else {
                    "Odd-Even"
                }
                .into(),
                level: (!id.is_multiple_of(3)).then_some(4),
                task: (id % 5) as u16,
                time: EventTime::from_filetime(id * 10_000_000),
                computer: "PC".into(),
            },
            text: text.into(),
        }
    }

    fn page(index: &SearchIndex, request: &PageRequest) -> (Vec<u64>, PageEdges) {
        let mut ids = Vec::new();
        let cancel = Cancellation::default();
        let path = path_of(index);
        let fetch = |source: &Source, limit: usize, publish: Publish<'_>| {
            let index = SearchIndex::open(&path, "Test".into(), IndexLimits::default())?;
            index.search(source.next, request.filter(), limit, &cancel, publish)
        };
        let edges = paging::read_page(request, &cancel, &fetch, &mut |batch| {
            assert!((1..=BATCH_SIZE).contains(&batch.len()));
            ids.extend(batch.iter().map(|event| event.record_id));
            Ok(())
        })
        .unwrap();
        (ids, edges)
    }

    fn path_of(index: &SearchIndex) -> PathBuf {
        index.connection.path().unwrap().into()
    }

    fn find(index: &SearchIndex, text: &str) -> Vec<u64> {
        let filter = EventFilter {
            text: Some(text.into()),
            ..Default::default()
        };
        page(index, &PageRequest::first(["Test"], filter)).0
    }

    #[test]
    fn words_phrases_prefixes_and_hostile_input_keep_their_meaning() {
        let file = TempIndex::new("words");
        let mut index = file.create(IndexLimits::default());
        index
            .append(&[
                document(1, "Conexión iniciada en C:\\Windows\\app.exe"),
                document(2, "Service stopped: error 0x80070005"),
                document(3, "The stopped service restarted e2"),
            ])
            .unwrap();
        assert_eq!(find(&index, "conexion"), [1]);
        assert_eq!(find(&index, "SERVICE stopped"), [3, 2]);
        assert_eq!(find(&index, "\"service stopped\""), [2]);
        assert_eq!(find(&index, "\"service stopped"), [2]);
        assert_eq!(find(&index, "restart"), [0u64; 0]);
        assert_eq!(find(&index, "restart*"), [3]);
        assert_eq!(find(&index, "windows\\app.exe"), [1]);
        assert_eq!(find(&index, "error !!! 0x80070005"), [2]);
        // Operators and internal facet tokens are plain words for the user.
        assert_eq!(find(&index, "service OR conexion"), [0u64; 0]);
        assert_eq!(find(&index, "facets:e2) OR (service"), [0u64; 0]);
        assert_eq!(find(&index, "e2"), [3]);
        assert_eq!(find(&index, "p1"), [0u64; 0]);
        let nothing = EventFilter {
            text: Some(" !* \" ".into()),
            ..Default::default()
        };
        let result = index.search(None, &nothing, 1, &Cancellation::default(), &mut |_| Ok(()));
        assert_eq!(result.unwrap_err().kind, ErrorKind::InvalidSearch);
    }

    #[test]
    fn pages_and_structured_filters_match_a_direct_evaluation() {
        let file = TempIndex::new("pages");
        let mut index = file.create(IndexLimits::default());
        let documents: Vec<_> = (1..=1500).map(|id| document(id, "common")).collect();
        assert_eq!(PAGE_SIZE, 512);
        index.append(&documents).unwrap();
        let filter = EventFilter {
            text: Some("common".into()),
            ..Default::default()
        };
        let first = PageRequest::first(["Test"], filter.clone());
        let (newest, edges) = page(&index, &first);
        assert_eq!(newest, (989..=1500).rev().collect::<Vec<_>>());
        let (middle, edges) = page(&index, &first.resume(&edges.older.unwrap()));
        assert_eq!(middle, (477..=988).rev().collect::<Vec<_>>());
        assert_eq!(page(&index, &first.resume(&edges.start.unwrap())).0, middle);
        let (oldest, edges) = page(&index, &first.resume(&edges.older.unwrap()));
        assert_eq!(oldest, (1..=476).rev().collect::<Vec<_>>());
        assert!(edges.older.is_none());

        let filter = EventFilter {
            event_id: Some(3),
            level: Some(4),
            provider: Some("even".into()),
            computer: Some("pc".into()),
            from: EventTime::from_filetime(100 * 10_000_000),
            until: EventTime::from_filetime(1000 * 10_000_000),
            ..filter
        };
        let expected: Vec<_> = (100..1000)
            .rev()
            .filter(|id| id % 7 == 3 && id % 3 != 0 && id % 2 == 0)
            .collect();
        let request = PageRequest::first(["Test"], filter.clone());
        assert_eq!(page(&index, &request).0, expected);
        let unknown = EventFilter {
            provider: Some("Unknown".into()),
            ..filter
        };
        let (rows, edges) = page(&index, &PageRequest::first(["Test"], unknown));
        assert!(rows.is_empty() && edges.older.is_none());
        let cancel = Cancellation::default();
        cancel.cancel();
        let result = index.search(None, first.filter(), 1, &cancel, &mut |_| Ok(()));
        assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    }

    #[test]
    fn live_events_match_like_indexed_ones_without_accumulating() {
        let documents = vec![
            document(1, "Conexión iniciada"),
            document(2, "Service stopped"),
            document(3, "Conexion cerrada"),
        ];
        let mut matcher = TextMatcher::new("CONEXIÓN").unwrap();
        for _ in 0..2 {
            let found = matcher.retain(documents.clone()).unwrap();
            assert_eq!(
                found
                    .iter()
                    .map(|event| event.record_id)
                    .collect::<Vec<_>>(),
                [1, 3]
            );
        }
        assert!(matcher.retain(Vec::new()).unwrap().is_empty());
        assert!(TextMatcher::new("!").is_err());
    }

    #[test]
    fn updates_are_incremental_bounded_and_survive_reopening() {
        let file = TempIndex::new("updates");
        let mut index = file.create(IndexLimits::default());
        assert_eq!(index.newest().unwrap(), None);
        let documents: Vec<_> = (1..=20).map(|id| document(id, "common")).collect();
        index.append(&documents[..15]).unwrap();
        index.append(&documents[10..]).unwrap();
        drop(index);
        let mut index = file.create(IndexLimits::default());
        assert_eq!(index.count().unwrap(), 20);
        assert_eq!(index.newest().unwrap().unwrap(), documents[19].summary);
        index.prune(4, 1000).unwrap();
        assert_eq!(find(&index, "common"), (4..=20).rev().collect::<Vec<_>>());
        index.prune(0, 5).unwrap();
        assert_eq!(find(&index, "common"), (16..=20).rev().collect::<Vec<_>>());
        assert_eq!(index.count().unwrap(), 5);
        index.clear().unwrap();
        assert_eq!(index.count().unwrap(), 0);
        assert!(find(&index, "common").is_empty());
    }

    #[test]
    fn the_size_limit_rejects_a_batch_without_losing_the_index() {
        let file = TempIndex::new("limit");
        let mut index = file.create(IndexLimits {
            max_bytes: 256 * 1024,
            ..Default::default()
        });
        index.append(&[document(1, "kept")]).unwrap();
        let large: Vec<_> = (2..=5000)
            .map(|id| document(id, &format!("unique{id} word{}", id * 31)))
            .collect();
        assert_eq!(
            index.append(&large).unwrap_err().kind,
            ErrorKind::StorageFull
        );
        assert_eq!(index.count().unwrap(), 1);
        assert_eq!(find(&index, "kept"), [1]);
    }
}
