//! Phases of an indexed search over a synthetic on-disk index.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rustyevents::{
        domain::{Cancellation, EventFilter, EventSummary, EventTime, IndexDocument},
        paging::PAGE_SIZE,
        storage::{IndexLimits, SearchIndex},
    };
    use std::{fs, hint::black_box, time::Instant};

    const SAMPLES: usize = 11;
    let count = std::env::var("WINTRACE_BENCH_DOCUMENTS")
        .map_or(Ok(1_000_000), |value| value.parse::<u64>())?;
    if count == 0 {
        return Err("WINTRACE_BENCH_DOCUMENTS must be positive".into());
    }
    let directory = std::env::temp_dir().join(format!("rustyevents-bench-{}", std::process::id()));
    fs::create_dir(&directory)?;
    let path = directory.join("synthetic.db");
    let limits = IndexLimits {
        max_events: count,
        max_bytes: 8 * 1024 * 1024 * 1024,
        ..Default::default()
    };
    let channel: std::sync::Arc<str> = "Synthetic".into();
    // One event per second.
    let time = |id: u64| EventTime::from_filetime(id * 10_000_000);
    let document = |id: u64| {
        let token = if id.is_multiple_of(997) {
            "timeout"
        } else {
            "ready"
        };
        IndexDocument {
            summary: EventSummary {
                channel: channel.clone(),
                record_id: id,
                event_id: (id % 4096) as u16,
                provider: format!("Provider-{}", id % 257).into(),
                level: Some((id % 5) as u8),
                task: 0,
                time: time(id),
                computer: "SYNTHETIC".into(),
            },
            text: format!(
                "provider{} service status {token} code{}",
                id % 257,
                id % 4096
            ),
        }
    };

    let run = || -> Result<(), Box<dyn std::error::Error>> {
        let mut index = SearchIndex::create(&path, "Synthetic".into(), limits)?;
        let mut writing = std::time::Duration::ZERO;
        let mut next = 1;
        while next <= count {
            let end = (next + 511).min(count);
            let documents: Vec<_> = (next..=end).map(document).collect();
            let started = Instant::now();
            index.append(&documents)?;
            writing += started.elapsed();
            next = end + 1;
        }
        drop(index);
        println!(
            "fts5_index documents={count} elapsed_us={} bytes={}",
            writing.as_micros(),
            fs::metadata(&path)?.len()
        );

        let text = |text: &str| EventFilter {
            text: Some(text.into()),
            ..Default::default()
        };
        let common_with = |filter: EventFilter| EventFilter {
            text: Some("service".into()),
            ..filter
        };
        let cases = [
            ("rare", text("timeout")),
            ("common", text("service")),
            ("phrase", text("\"service status\"")),
            ("prefix", text("serv*")),
            (
                "common_rare_id",
                common_with(EventFilter {
                    event_id: Some(77),
                    ..Default::default()
                }),
            ),
            (
                "common_oldest_5_percent",
                common_with(EventFilter {
                    until: time(count / 20 + 1),
                    ..Default::default()
                }),
            ),
            (
                "common_all_times",
                common_with(EventFilter {
                    from: time(0),
                    ..Default::default()
                }),
            ),
        ];
        // Every sample opens its own connection, as the viewer does for each page.
        for (name, filter) in cases {
            for sample in 0..SAMPLES {
                let started = Instant::now();
                let (mut first, mut rows) = (None, 0);
                SearchIndex::open(&path, channel.clone(), limits)?.search(
                    None,
                    &filter,
                    PAGE_SIZE + 1,
                    &Cancellation::default(),
                    &mut |batch| {
                        first.get_or_insert_with(|| started.elapsed());
                        rows += black_box(batch).len();
                        Ok(())
                    },
                )?;
                println!(
                    "fts5_page query={name} sample={sample} rows={rows} first_us={} elapsed_us={}",
                    first.unwrap_or_default().as_micros(),
                    started.elapsed().as_micros()
                );
            }
        }

        // Costs that the viewer avoids, measured on the same index and expression.
        let connection = rusqlite::Connection::open(&path)?;
        for (name, sql) in [
            (
                "count_all",
                "SELECT count(*) FROM search WHERE search MATCH ?1",
            ),
            (
                "visit_all",
                "SELECT sum(rowid) FROM search WHERE search MATCH ?1",
            ),
            (
                "score_all",
                "SELECT bm25(search) FROM search WHERE search MATCH ?1",
            ),
            (
                "rank_top_50",
                "SELECT rowid FROM search WHERE search MATCH ?1 ORDER BY rank, rowid LIMIT 50",
            ),
        ] {
            let mut statement = connection.prepare(sql)?;
            for sample in 0..SAMPLES {
                let started = Instant::now();
                let mut rows = statement.query(["message : \"service\""])?;
                let mut returned = 0;
                while let Some(row) = rows.next()? {
                    black_box(row.get_ref(0)?);
                    returned += 1;
                }
                println!(
                    "fts5_phase query={name} sample={sample} rows={returned} elapsed_us={}",
                    started.elapsed().as_micros()
                );
            }
        }
        Ok(())
    };
    let result = run();
    fs::remove_dir_all(&directory)?;
    result
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The RustyEvents index requires Windows.");
}
