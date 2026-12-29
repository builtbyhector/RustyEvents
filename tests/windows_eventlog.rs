//! Read-only integration checks against the existing Windows Event Log service.

#![cfg(windows)]

use std::{
    fs,
    path::Path,
    process::Command,
    sync::mpsc::TryRecvError,
    thread,
    time::{Duration, Instant},
};

use rustyevents::{
    access,
    domain::{Cancellation, ErrorKind, EventFilter, EventSummary, TraceError},
    eventlog::{self, PRIMARY_CHANNELS},
    export::ExportFormat,
    indexer::{IndexConfig, IndexState},
    paging::{PAGE_SIZE, PageEdges, PageRequest},
    service::{EventService, ExportSource, ExportUpdate, LiveUpdate, PageUpdate, Request},
    storage::IndexLimits,
};

fn read(request: &PageRequest) -> Result<(Vec<EventSummary>, PageEdges), TraceError> {
    let mut rows = Vec::new();
    let edges = eventlog::read_page(request, &Cancellation::default(), |batch| {
        assert!((1..=64).contains(&batch.len()));
        rows.extend(batch);
        assert!(rows.len() <= PAGE_SIZE);
        Ok(())
    })?;
    Ok((rows, edges))
}

#[test]
fn enumerates_real_channels_and_reads_with_existing_permissions() {
    let catalog = eventlog::enumerate_channels(&Cancellation::default()).unwrap();
    for channel in PRIMARY_CHANNELS {
        assert!(
            catalog
                .iter()
                .any(|name| name.eq_ignore_ascii_case(channel))
        );
        let result = read(&PageRequest::first([channel], EventFilter::default()));
        match result {
            Ok((rows, _)) => {
                assert!(
                    rows.windows(2)
                        .all(|pair| pair[0].record_id > pair[1].record_id)
                );
            }
            Err(error) if channel == "Security" => {
                assert_eq!(error.kind, ErrorKind::AccessDenied);
                assert!(error.hresult.is_some());
            }
            Err(error) => panic!("{channel}: {error}"),
        }
    }
}

#[test]
fn reads_system_details_and_applies_native_filters() {
    let first = PageRequest::first(["System"], EventFilter::default());
    let (rows, _) = read(&first).unwrap();
    let event = rows
        .first()
        .expect("System must contain a real event for this test");
    assert!(!event.provider.is_empty());
    let filter = EventFilter {
        event_id: Some(event.event_id),
        level: event.level,
        ..Default::default()
    };
    let (filtered, _) = read(&PageRequest::first(["System"], filter.clone())).unwrap();
    assert!(filtered.iter().any(|row| row == event));
    assert!(
        filtered
            .iter()
            .all(|row| Some(row.event_id) == filter.event_id)
    );
    if let Some(level) = filter.level {
        assert!(filtered.iter().all(|row| row.level == Some(level)));
    }

    let (xml, message) = eventlog::with_event(event, &Cancellation::default(), |view| {
        (view.xml(), view.message())
    })
    .unwrap();
    let xml = xml.unwrap();
    assert!(xml.contains("<Event ") && xml.contains("</Event>"));
    assert!(xml.contains(&format!(
        "<EventRecordID>{}</EventRecordID>",
        event.record_id
    )));
    match message {
        Ok(message) => assert!(!message.trim().is_empty()),
        Err(error) => assert!(error.hresult.is_some() || error.kind == ErrorKind::InvalidData),
    }
}

#[test]
fn pages_do_not_overlap_and_can_be_repeated() {
    let first = PageRequest::first(["System"], EventFilter::default());
    let (newest, edges) = read(&first).unwrap();
    assert_eq!(
        read(&first.resume(&edges.start.unwrap())).unwrap().0,
        newest
    );
    if let Some(older) = edges.older {
        assert_eq!(newest.len(), PAGE_SIZE);
        let (previous, _) = read(&first.resume(&older)).unwrap();
        let boundary = newest.last().unwrap().record_id;
        assert!(previous.first().unwrap().record_id < boundary);
        assert!(
            previous
                .windows(2)
                .all(|pair| pair[0].record_id > pair[1].record_id)
        );
        assert_eq!(read(&first.resume(&older)).unwrap().0, previous);
    }
}

#[test]
fn merges_channels_by_time_and_reports_the_ones_it_cannot_read() {
    let missing = "RustyEvents/Nonexistent-Channel";
    let first = PageRequest::first(["System", "Application", missing], EventFilter::default());
    let (mut rows, edges) = read(&first).unwrap();
    assert_eq!(edges.failures.len(), 1);
    assert_eq!(&*edges.failures[0].0, missing);
    if let Some(older) = edges.older {
        rows.extend(read(&first.resume(&older)).unwrap().0);
    }
    for channel in ["System", "Application"] {
        let merged: Vec<_> = rows.iter().filter(|row| &*row.channel == channel).collect();
        let (alone, _) = read(&PageRequest::first([channel], EventFilter::default())).unwrap();
        // The merged pages hold the newest events of each channel, without gaps. Events
        // raised between the two reads only appear in the second one.
        let skipped = alone
            .iter()
            .take_while(|event| merged.first().is_some_and(|row| **row != **event))
            .count();
        assert!(skipped < 50, "{channel}");
        assert!(merged.iter().zip(&alone[skipped..]).all(|(a, b)| *a == b));
    }
    for pair in rows.windows(2) {
        // Within a channel the record order prevails if the clock was changed.
        assert!(
            pair[0].channel == pair[1].channel
                || pair[0].time.map(|time| time.filetime())
                    >= pair[1].time.map(|time| time.filetime())
        );
    }
}

#[test]
fn filtered_pages_match_a_local_evaluation_in_both_directions() {
    let everything = PageRequest::first(["System"], EventFilter::default());
    let (rows, _) = read(&everything).unwrap();
    // The most frequent provider of the first page is likely to span several pages.
    let provider = rows
        .iter()
        .map(|row| &row.provider)
        .max_by_key(|name| rows.iter().filter(|row| row.provider == **name).count())
        .expect("System must contain a real event for this test");
    let newest = rows[0].time.unwrap();
    let oldest = rows.last().unwrap().time.unwrap();
    let filter = EventFilter {
        provider: Some(provider.to_lowercase()),
        computer: Some(rows[0].computer.to_string()),
        ..Default::default()
    };
    let bounded = EventFilter {
        from: Some(oldest),
        until: Some(newest),
        ..filter.clone()
    };
    let (found, _) = read(&PageRequest::first(["System"], bounded)).unwrap();
    let last = rows.last().unwrap().record_id;
    let within = |event: &&EventSummary| {
        event.provider.eq_ignore_ascii_case(provider)
            && event.computer.eq_ignore_ascii_case(&rows[0].computer)
            && event.time.is_some_and(|time| {
                (oldest.filetime()..newest.filetime()).contains(&time.filetime())
            })
    };
    // Events older than the first page can share its time range after a clock change.
    assert_eq!(
        found
            .iter()
            .filter(|event| event.record_id >= last)
            .collect::<Vec<_>>(),
        rows.iter().filter(within).collect::<Vec<_>>()
    );
    assert!(found.iter().all(|event| within(&event)));

    let first = PageRequest::first(["System"], filter);
    let (page, edges) = read(&first).unwrap();
    if let Some(older) = edges.older {
        let (older, edges) = read(&first.resume(&older)).unwrap();
        assert!(older[0].record_id < page.last().unwrap().record_id);
        assert_eq!(read(&first.resume(&edges.start.unwrap())).unwrap().0, older);
    }
}

#[test]
fn indexes_a_real_channel_searches_it_and_deletes_it() {
    let directory = std::env::temp_dir().join(format!("rustyevents-index-{}", std::process::id()));
    let config = IndexConfig {
        directory: directory.clone(),
        limits: IndexLimits {
            max_events: 300,
            ..Default::default()
        },
        enabled: true,
    };
    let service = EventService::new(config.clone(), || {}).unwrap();
    assert_eq!(service.index_state("System"), None);
    service.enable_index("System");
    let deadline = Instant::now() + Duration::from_secs(60);
    let wait = |done: &dyn Fn() -> bool| {
        while !done() {
            assert!(Instant::now() < deadline, "index did not finish");
            thread::sleep(Duration::from_millis(20));
        }
    };
    wait(&|| !matches!(service.index_state("System"), Some(IndexState::Syncing(_))));
    let Some(IndexState::Ready(count)) = service.index_state("System") else {
        panic!("{:?}", service.index_state("System"));
    };
    assert!((1..=300).contains(&count));

    // Any word of a recent message must find that event, with the same properties.
    let (rows, _) = read(&PageRequest::first(["System"], EventFilter::default())).unwrap();
    let (event, word) = rows
        .iter()
        .take(100)
        .find_map(|event| {
            let message =
                eventlog::with_event(event, &Cancellation::default(), |view| view.message());
            let message = message.ok()?.ok()?;
            let word = message
                .split(|character: char| !character.is_alphanumeric())
                .find(|word| word.len() > 4)?;
            Some((event.clone(), word.to_owned()))
        })
        .expect("System must contain a recent event with a message for this test");
    let request = PageRequest::first(
        ["System"],
        EventFilter {
            text: Some(word),
            event_id: Some(event.event_id),
            provider: Some(event.provider.to_string()),
            ..Default::default()
        },
    );
    let page = service.page(request.clone());
    let mut found = Vec::new();
    while let PageUpdate::Batch(batch) = receive(&page, deadline) {
        found.extend(batch);
    }
    assert!(found.contains(&event));
    assert!(
        found
            .iter()
            .all(|row| row.event_id == event.event_id && row.provider == event.provider)
    );

    let analysis = service.analyse(&request);
    let figures = loop {
        let figures = receive(&analysis, deadline);
        if figures.complete {
            break figures;
        }
    };
    assert_eq!(figures.total, found.len() as u64);
    assert_eq!(
        figures
            .groups
            .values()
            .map(|group| group.count)
            .sum::<u64>(),
        figures.total
    );

    // Only this user, administrators and the system can open the files.
    let output = Command::new("icacls").arg(&directory).output().unwrap();
    let permissions = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(permissions.matches("(F)").count(), 3, "{permissions}");
    assert!(!permissions.contains("(I)"), "{permissions}");
    let bytes = service.index_statuses()[0].bytes;
    assert!(bytes > 0);

    // A paused index keeps its data, also for the next session.
    service.disable_index("System");
    let marker = directory.join("System.off");
    wait(&|| marker.exists());
    let restarted = EventService::new(config, || {}).unwrap();
    assert_eq!(restarted.index_state("System"), Some(IndexState::Disabled));
    drop(restarted);
    assert!(directory.join("System.db").exists());
    service.enable_index("System");
    wait(&|| matches!(service.index_state("System"), Some(IndexState::Ready(_))));
    assert!(!marker.exists());

    // The restricted log is refused, and data from an earlier version is deleted.
    fs::write(directory.join("Security.db"), b"old").unwrap();
    service.enable_index("Security");
    wait(&|| matches!(service.index_state("Security"), Some(IndexState::Failed(_))));
    let Some(IndexState::Failed(error)) = service.index_state("Security") else {
        unreachable!();
    };
    assert_eq!(error.kind, ErrorKind::IndexForbidden);
    assert!(!directory.join("Security.db").exists());

    service.remove_index("System");
    assert_eq!(service.index_state("System"), None);
    wait(&|| fs::read_dir(&directory).unwrap().next().is_none());
    fs::remove_dir(&directory).unwrap();
}

#[test]
fn rejects_unknown_channels_and_stops_publishing_after_cancellation() {
    let request = PageRequest::first(["RustyEvents/Nonexistent-Channel"], EventFilter::default());
    let error = read(&request).unwrap_err();
    assert_eq!(error.kind, ErrorKind::ChannelNotFound);
    assert!(error.hresult.is_some());

    let cancel = Cancellation::default();
    let request = PageRequest::first(["System"], EventFilter::default());
    let mut batches = 0;
    let result = eventlog::read_page(&request, &cancel, |_| {
        batches += 1;
        cancel.cancel();
        Ok(())
    });
    assert_eq!(batches, 1);
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
}

#[test]
fn receives_new_events_that_match_the_filter_until_it_is_dropped() {
    let config = IndexConfig {
        directory: std::env::temp_dir().join("rustyevents-live-unused"),
        limits: IndexLimits::default(),
        enabled: true,
    };
    let service = EventService::new(config, || {}).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let channels = [
        "System",
        "Windows PowerShell",
        "RustyEvents/Nonexistent-Channel",
    ];
    // Windows PowerShell logs its own start with this word in every language.
    let filter = EventFilter {
        text: Some("HostApplication".into()),
        ..Default::default()
    };
    for _ in 0..2 {
        let live = service
            .live(channels.map(Into::into).to_vec(), filter.clone())
            .unwrap();
        let LiveUpdate::Started(failures) = receive(&live, deadline) else {
            panic!("events before the start of the subscription");
        };
        assert_eq!(failures.len(), 1);
        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", "exit"])
            .status()
            .unwrap();
        assert!(status.success());
        let LiveUpdate::Events(events) = receive(&live, deadline) else {
            panic!("the subscription started twice");
        };
        assert!(
            events
                .iter()
                .all(|event| &*event.channel == "Windows PowerShell")
        );
        let detail = receive(&service.detail(events[0].clone()), deadline);
        assert!(detail.message.unwrap().contains("HostApplication"));
        // The next iteration only starts if dropping this request wakes the worker.
    }
}

fn unindexed_service() -> EventService {
    let config = IndexConfig {
        directory: std::env::temp_dir().join("rustyevents-unused"),
        limits: IndexLimits::default(),
        enabled: false,
    };
    EventService::new(config, || {}).unwrap()
}

fn whole_page(service: &EventService, request: PageRequest) -> (Vec<EventSummary>, PageEdges) {
    let page = service.page(request);
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut rows = Vec::new();
    loop {
        match receive(&page, deadline) {
            PageUpdate::Batch(batch) => rows.extend(batch),
            PageUpdate::Finished(edges) => return (rows, edges),
        }
    }
}

fn export(service: &EventService, path: &Path, source: ExportSource, format: ExportFormat) -> u64 {
    let job = service.export_to(path.into(), source, format);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let ExportUpdate::Finished { events, failures } = receive(&job, deadline) {
            assert_eq!(failures, 0);
            return events;
        }
    }
}

#[test]
fn reads_searches_and_exports_an_evtx_file_like_its_channel() {
    let directory = std::env::temp_dir().join(format!("rustyevents-files-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("copia ñ.evtx");
    let (newest, _) = read(&PageRequest::first(["System"], EventFilter::default())).unwrap();
    let last = newest[0].record_id;
    let status = Command::new("wevtutil")
        .args(["epl", "System"])
        .arg(&path)
        .arg(format!(
            "/q:*[System[EventRecordID>{} and EventRecordID<={last}]]",
            last.saturating_sub(1300)
        ))
        .status()
        .unwrap();
    assert!(status.success());
    let other = directory.join("other.evtx");
    fs::write(&other, "not an event log").unwrap();

    let opened =
        EventService::open_files(&[path.clone(), other], &Cancellation::default()).unwrap();
    let records = *opened[0].records.as_ref().unwrap();
    assert!(opened[1].records.is_err());
    let file = opened[0].path.clone();
    assert!(!eventlog::allows_index(&file).unwrap());

    // The pages cover the file once and agree with the channel.
    let service = unindexed_service();
    let all = PageRequest::first([file.clone()], EventFilter::default());
    let mut rows = Vec::new();
    let mut request = all.clone();
    loop {
        let (page, edges) = whole_page(&service, request);
        rows.extend(page);
        let Some(older) = edges.older else { break };
        request = all.resume(&older);
    }
    assert_eq!(rows.len() as u64, records);
    assert!(
        rows.windows(2)
            .all(|pair| pair[0].record_id > pair[1].record_id)
    );
    for (copy, original) in rows.iter().zip(&newest) {
        assert_eq!(copy.record_id, original.record_id);
        assert_eq!(copy.time, original.time);
        assert_eq!(copy.provider, original.provider);
    }

    // A search in the file finds the event that has the word, over several pages too.
    let deadline = Instant::now() + Duration::from_secs(60);
    let (event, word) = rows
        .iter()
        .rev()
        .take(50)
        .find_map(|event| {
            let detail = receive(&service.detail(event.clone()), deadline);
            let message = detail.message.ok()?;
            let word = message
                .split(|character: char| !character.is_alphanumeric())
                .find(|word| word.len() > 4)?;
            Some((event.clone(), word.to_owned()))
        })
        .expect("the file must contain an event with a message for this test");
    let search = PageRequest::first(
        [file.clone()],
        EventFilter {
            text: Some(word),
            ..Default::default()
        },
    );
    let mut found = Vec::new();
    let mut request = search.clone();
    loop {
        let (page, edges) = whole_page(&service, request);
        found.extend(page);
        let Some(older) = edges.older else { break };
        request = search.resume(&older);
    }
    assert!(found.contains(&event));
    assert!(
        found
            .windows(2)
            .all(|pair| pair[0].record_id > pair[1].record_id)
    );

    // Both formats hold every match in order, and a selection only its own events.
    let json = directory.join("all.json");
    let source = ExportSource::Query(all.clone());
    assert_eq!(export(&service, &json, source, ExportFormat::Json), records);
    let text = fs::read_to_string(&json).unwrap();
    let lines: Vec<_> = text.lines().filter(|line| line.starts_with('{')).collect();
    assert_eq!(lines.len(), rows.len());
    for (line, row) in lines.iter().zip(&rows) {
        assert!(line.contains(&format!("\"record_id\":{},", row.record_id)));
        assert!(line.contains("\"channel\":\"System\""));
        assert!(!line.contains("\"message\":null"));
    }
    let csv = directory.join("some.csv");
    let some = vec![newest[1].clone(), rows[0].clone(), newest[0].clone()];
    let source = ExportSource::Events(some);
    assert_eq!(export(&service, &csv, source, ExportFormat::Csv), 3);
    let text = fs::read_to_string(&csv).unwrap();
    assert!(text.starts_with("\u{feff}time_utc,"));
    assert_eq!(text.matches("copia ñ.evtx").count(), 1);
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 4);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_channel_that_allows_an_index_is_readable_without_elevation() {
    let mut allowed = 0;
    for channel in eventlog::enumerate_channels(&Cancellation::default()).unwrap() {
        if !eventlog::allows_index(&channel).unwrap_or(false) {
            continue;
        }
        allowed += 1;
        // Disabled and analytic channels fail for reasons other than permissions.
        if let Err(error) = eventlog::extent(&channel) {
            assert_ne!(error.kind, ErrorKind::AccessDenied, "{channel}");
        }
    }
    assert!(allowed > 0);
    assert!(!eventlog::allows_index("Security").unwrap());
}

/// Run it from a terminal opened as administrator with
/// `cargo test --test windows_eventlog -- --ignored`.
#[test]
#[ignore = "needs an elevated terminal"]
fn an_elevated_process_reads_security_but_leaves_the_indexes_alone() {
    assert!(access::is_elevated(), "the terminal is not elevated");
    read(&PageRequest::first(["Security"], EventFilter::default())).unwrap();
    assert!(!eventlog::allows_index("Security").unwrap());
    assert!(!IndexConfig::from_env().enabled);

    let directory = std::env::temp_dir().join(format!("rustyevents-admin-{}", std::process::id()));
    let config = IndexConfig {
        directory: directory.clone(),
        limits: IndexLimits::default(),
        enabled: false,
    };
    let service = EventService::new(config, || {}).unwrap();
    service.enable_index("System");
    service.sync_indexes();
    thread::sleep(Duration::from_secs(1));
    assert_eq!(service.index_state("System"), None);
    assert!(!directory.exists());
}

fn receive<T>(request: &Request<T>, deadline: Instant) -> T {
    loop {
        match request.try_recv() {
            Ok(result) => return result.unwrap(),
            Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(5)),
            Err(TryRecvError::Disconnected) => panic!("operation ended without a result"),
        }
        assert!(Instant::now() < deadline, "operation did not finish");
    }
}
