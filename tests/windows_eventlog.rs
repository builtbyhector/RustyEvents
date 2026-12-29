//! Read-only integration checks against the existing Windows Event Log service.

#![cfg(windows)]

use std::{
    fs,
    process::Command,
    sync::mpsc::TryRecvError,
    thread,
    time::{Duration, Instant},
};

use wintrace::{
    domain::{Cancellation, ErrorKind, EventFilter, EventSummary, TraceError},
    eventlog::{self, PAGE_SIZE, PRIMARY_CHANNELS, PageEdges, PageRequest},
    indexer::{IndexConfig, IndexState},
    service::{EventService, PageUpdate},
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
        let result = read(&PageRequest::first(channel, EventFilter::default()));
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
    let first = PageRequest::first("System", EventFilter::default());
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
    let (filtered, _) = read(&PageRequest::first("System", filter.clone())).unwrap();
    assert!(filtered.iter().any(|row| row == event));
    assert!(
        filtered
            .iter()
            .all(|row| Some(row.event_id) == filter.event_id)
    );
    if let Some(level) = filter.level {
        assert!(filtered.iter().all(|row| row.level == Some(level)));
    }

    let (xml, message) = eventlog::with_event("System", event, &Cancellation::default(), |view| {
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
fn pages_in_both_directions_without_overlap() {
    let first = PageRequest::first("System", EventFilter::default());
    let (newest, edges) = read(&first).unwrap();
    if let Some(older) = edges.older {
        assert_eq!(newest.len(), PAGE_SIZE);
        let (previous, edges) = read(&first.resume(older)).unwrap();
        let boundary = newest.last().unwrap().record_id;
        assert!(previous.first().unwrap().record_id < boundary);
        assert!(
            previous
                .windows(2)
                .all(|pair| pair[0].record_id > pair[1].record_id)
        );
        let (mut back, _) = read(&first.resume(edges.newer.unwrap())).unwrap();
        back.reverse();
        assert_eq!(back, newest);
    }
}

#[test]
fn filtered_pages_match_a_local_evaluation_in_both_directions() {
    let everything = PageRequest::first("System", EventFilter::default());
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
    let (found, _) = read(&PageRequest::first("System", bounded)).unwrap();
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

    let first = PageRequest::first("System", filter);
    let (page, edges) = read(&first).unwrap();
    if let Some(older) = edges.older {
        let (older, edges) = read(&first.resume(older)).unwrap();
        assert!(older[0].record_id < page.last().unwrap().record_id);
        let (mut back, _) = read(&first.resume(edges.newer.unwrap())).unwrap();
        back.reverse();
        assert_eq!(back, page);
    }
}

#[test]
fn indexes_a_real_channel_searches_it_and_deletes_it() {
    let directory = std::env::temp_dir().join(format!("wintrace-index-{}", std::process::id()));
    let config = IndexConfig {
        directory: directory.clone(),
        limits: IndexLimits {
            max_events: 300,
            ..Default::default()
        },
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
    let (rows, _) = read(&PageRequest::first("System", EventFilter::default())).unwrap();
    let (event, word) = rows
        .iter()
        .take(100)
        .find_map(|event| {
            let message = eventlog::with_event("System", event, &Cancellation::default(), |view| {
                view.message()
            });
            let message = message.ok()?.ok()?;
            let word = message
                .split(|character: char| !character.is_alphanumeric())
                .find(|word| word.len() > 4)?;
            Some((event.clone(), word.to_owned()))
        })
        .expect("System must contain a recent event with a message for this test");
    let request = PageRequest::first(
        "System",
        EventFilter {
            text: Some(word),
            event_id: Some(event.event_id),
            provider: Some(event.provider.to_string()),
            ..Default::default()
        },
    );
    let page = service.page(request);
    let mut found = Vec::new();
    loop {
        match page.try_recv() {
            Ok(Ok(PageUpdate::Batch(batch))) => found.extend(batch),
            Ok(Ok(PageUpdate::Finished(_))) => break,
            Ok(Err(error)) => panic!("{error}"),
            Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(5)),
            Err(TryRecvError::Disconnected) => panic!("search ended without a result"),
        }
        assert!(Instant::now() < deadline);
    }
    assert!(found.contains(&event));
    assert!(
        found
            .iter()
            .all(|row| row.event_id == event.event_id && row.provider == event.provider)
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
    let request = PageRequest::first("WinTrace/Nonexistent-Channel", EventFilter::default());
    let error = read(&request).unwrap_err();
    assert_eq!(error.kind, ErrorKind::ChannelNotFound);
    assert!(error.hresult.is_some());

    let cancel = Cancellation::default();
    let request = PageRequest::first("System", EventFilter::default());
    let mut batches = 0;
    let result = eventlog::read_page(&request, &cancel, |_| {
        batches += 1;
        cancel.cancel();
        Ok(())
    });
    assert_eq!(batches, 1);
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
}
