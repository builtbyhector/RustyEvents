#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rustyevents::{
        domain::{Cancellation, EventFilter},
        eventlog,
        indexer::IndexConfig,
        paging::PageRequest,
        service::EventService,
        storage::IndexLimits,
    };
    use std::{hint::black_box, time::Instant};

    let channel = std::env::var("WINTRACE_BENCH_CHANNEL").unwrap_or_else(|_| "System".into());
    let phase = std::env::var("WINTRACE_BENCH_PHASE").unwrap_or_else(|_| "metadata".into());
    let cancel = Cancellation::default();
    // An asterisk stands for every channel with events.
    let channels: Vec<_> = if channel == "*" {
        eventlog::enumerate_channels(&cancel)?
            .into_iter()
            .filter(|name| eventlog::extent(name).is_ok_and(|(records, _)| records > 0))
            .collect()
    } else {
        channel.split(';').map(str::to_owned).collect()
    };
    let request = PageRequest::first(channels, EventFilter::default());
    let read = || {
        let mut rows = Vec::new();
        eventlog::read_page(&request, &cancel, |batch| {
            rows.extend(batch);
            Ok(())
        })?;
        Ok::<_, rustyevents::domain::TraceError>(rows)
    };

    match phase.as_str() {
        "metadata" => {
            for sample in 0..11 {
                let started = Instant::now();
                let rows = black_box(read()?);
                println!(
                    "metadata sample={sample} rows={} elapsed_us={}",
                    rows.len(),
                    started.elapsed().as_micros()
                );
            }
        }
        "deep" => {
            // Follows cursors to the oldest page, then repeats the read of that page.
            let mut last = request.clone();
            let mut pages = 1;
            while let Some(older) = eventlog::read_page(&last, &cancel, |_| Ok(()))?.older {
                last = request.resume(&older);
                pages += 1;
            }
            for sample in 0..11 {
                let started = Instant::now();
                eventlog::read_page(&last, &cancel, |batch| {
                    black_box(batch);
                    Ok(())
                })?;
                println!(
                    "deep sample={sample} page={pages} elapsed_us={}",
                    started.elapsed().as_micros()
                );
            }
        }
        "analysis" => {
            let (wake, woken) = std::sync::mpsc::channel();
            let config = IndexConfig {
                directory: std::env::temp_dir().join("rustyevents-bench-unused"),
                limits: IndexLimits::default(),
                enabled: true,
            };
            let service = EventService::new(config, move || {
                let _ = wake.send(());
            })?;
            for sample in 0..11 {
                let started = Instant::now();
                let job = service.analyse(&request);
                let total = loop {
                    match job.try_recv() {
                        Ok(analysis) if analysis.as_ref().is_ok_and(|it| !it.complete) => {}
                        Ok(analysis) => break analysis?.total,
                        Err(_) => woken.recv()?,
                    }
                };
                println!(
                    "analysis sample={sample} events={total} elapsed_us={}",
                    started.elapsed().as_micros()
                );
            }
        }
        "documents" => {
            for sample in 0..11 {
                let started = Instant::now();
                let mut rows = 0;
                eventlog::read_new(&channel, None, 2048, &cancel, |documents| {
                    rows += black_box(documents).len();
                    Ok(())
                })?;
                println!(
                    "documents sample={sample} rows={rows} elapsed_us={}",
                    started.elapsed().as_micros()
                );
            }
        }
        "message" => {
            let rows = read()?;
            let event_id = std::env::var("WINTRACE_BENCH_EVENT_ID")
                .ok()
                .map(|value| value.parse::<u16>())
                .transpose()?;
            let event = rows
                .iter()
                .find(|row| event_id.is_none_or(|id| row.event_id == id))
                .ok_or("no matching event in the first page")?;
            eventlog::with_event(event, &cancel, |view| {
                for sample in 0..11 {
                    let started = Instant::now();
                    let message = black_box(view.message()?);
                    println!(
                        "message sample={sample} utf8_bytes={} elapsed_us={}",
                        message.len(),
                        started.elapsed().as_micros()
                    );
                }
                Ok::<_, rustyevents::domain::TraceError>(())
            })??;
        }
        _ => {
            return Err(
                "WINTRACE_BENCH_PHASE must be metadata, deep, analysis, documents or message"
                    .into(),
            );
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows Event Log benchmarks require Windows.");
}
