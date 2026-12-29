//! Synchronous, cancellable access to local Windows Event Log channels.
//!
//! Call these functions off the UI thread. Only owned Rust values leave this
//! module. Windows handles and borrowed render buffers are confined to calls.

mod native;

use std::{collections::HashMap, sync::Arc, thread, time::Duration};

pub(crate) use native::Signal;

use crate::{
    domain::{
        Cancellation, ChannelKind, ErrorKind, EventFilter, EventSummary, EventTime, IndexDocument,
        TraceError,
    },
    paging::{self, BATCH_SIZE, PageEdges, PageRequest, Publish, Source},
};

/// Channels per subscription. Fewer subscriptions make each wake cheaper.
const SUBSCRIPTION_CHANNELS: usize = 64;
/// Minimum time between two reads of the live events, which bounds the work in a burst.
const LIVE_INTERVAL: Duration = Duration::from_millis(200);

/// Local channel names shown even while discovery is pending.
pub const PRIMARY_CHANNELS: [&str; 3] = ["System", "Application", "Security"];

fn open(source: &Source, filter: &EventFilter) -> Result<native::Query, TraceError> {
    if is_file(&source.channel) {
        let query = native::Query::open(&source.channel, &xpath(filter, None)?, false)?;
        if source.skip > 0 {
            query.skip(source.skip)?;
        }
        return Ok(query);
    }
    if let Some(next) = source.next {
        // Seeking skips the records that a boundary predicate makes Windows evaluate.
        let query = native::Query::open(&source.channel, &xpath(filter, None)?, false)?;
        if query.seek_record(&source.channel, next, 0)? {
            return Ok(query);
        }
    }
    // The next record may have been overwritten since the previous page.
    native::Query::open(&source.channel, &xpath(filter, source.next)?, false)
}

fn xpath(filter: &EventFilter, newest: Option<u64>) -> Result<String, TraceError> {
    let mut terms = Vec::new();
    if let Some(id) = filter.event_id {
        terms.push(format!("EventID={id}"));
    }
    if let Some(level) = filter.level {
        terms.push(format!("Level={level}"));
    }
    if let Some(provider) = &filter.provider {
        terms.push(format!("Provider[@Name={}]", xpath_literal(provider)?));
    }
    if let Some(computer) = &filter.computer {
        terms.push(format!("Computer={}", xpath_literal(computer)?));
    }
    for (operator, bound) in [(">=", filter.from), ("<", filter.until)] {
        if let Some(time) = bound {
            terms.push(format!(
                "TimeCreated[@SystemTime{operator}'{}']",
                system_time(time)
            ));
        }
    }
    if let Some(newest) = newest {
        terms.push(format!("EventRecordID<={newest}"));
    }
    Ok(if terms.is_empty() {
        "*".into()
    } else {
        format!("*[System[{}]]", terms.join(" and "))
    })
}

/// Quotes a value. Windows documents no escape, so a value with both quotes has no literal.
fn xpath_literal(value: &str) -> Result<String, TraceError> {
    let quote = match (value.contains('\''), value.contains('"')) {
        (false, _) => '\'',
        (true, false) => '"',
        (true, true) => {
            return Err(TraceError {
                kind: ErrorKind::InvalidQuery,
                operation: "xpath",
                hresult: None,
                context: "value contains both kinds of quotation mark",
            });
        }
    };
    Ok(format!("{quote}{value}{quote}"))
}

fn system_time(time: EventTime) -> String {
    let fraction = time.filetime() % 10_000_000;
    format!("{}.{fraction:07}Z", time.to_string().replace(' ', "T"))
}

/// Enumerates local channel names. Inclusion does not imply read access.
pub fn enumerate_channels(cancel: &Cancellation) -> Result<Vec<String>, TraceError> {
    let mut channels = native::channels(cancel)?;
    channels.sort_by_cached_key(|name| name.to_ascii_lowercase());
    Ok(channels)
}

/// Reads at most one page and calls `publish` after each batch, newest first.
///
/// The callback may apply backpressure or return an error to stop the read.
/// A page can already have emitted rows when a subsequent native read fails.
/// A text predicate is not evaluated here, because Windows cannot search messages.
pub fn read_page(
    request: &PageRequest,
    cancel: &Cancellation,
    mut publish: impl FnMut(Vec<EventSummary>) -> Result<(), TraceError>,
) -> Result<PageEdges, TraceError> {
    let fetch = |source: &Source, limit: usize, publish: Publish<'_>| {
        read_source(source, request.filter(), limit, cancel, publish)
    };
    paging::read_page(request, cancel, &fetch, &mut publish)
}

/// Reports whether a source is the path of an EVTX file. Channel names have no backslash.
pub fn is_file(source: &str) -> bool {
    source.contains('\\')
}

/// Reads up to `limit` matching events of one source, newest first.
pub(crate) fn read_source(
    source: &Source,
    filter: &EventFilter,
    limit: usize,
    cancel: &Cancellation,
    publish: Publish<'_>,
) -> Result<(), TraceError> {
    let mut remaining = limit;
    read_documents(source, filter, false, limit, cancel, |documents| {
        remaining -= documents.len();
        publish(documents.into_iter().map(|item| item.summary).collect())?;
        Ok(remaining > 0)
    })
}

/// Reads matching events, newest first, until `publish` returns false.
///
/// The text of each document is only resolved if `with_text` is set. `expected`
/// is the number of events that the caller may need, which sizes the last batch.
pub(crate) fn read_documents(
    source: &Source,
    filter: &EventFilter,
    with_text: bool,
    expected: usize,
    cancel: &Cancellation,
    mut publish: impl FnMut(Vec<IndexDocument>) -> Result<bool, TraceError>,
) -> Result<(), TraceError> {
    cancel.check()?;
    if expected == 0 {
        return Ok(());
    }
    let query = open(source, filter)?;
    let mut render = native::SystemProperties::new()?;
    let mut messages = native::Messages::new(&source.channel);
    let channel = [source.channel.clone()];
    let mut read = 0;
    loop {
        let documents = {
            let left = expected.saturating_sub(read).max(1);
            let batch = query.next(left.min(BATCH_SIZE), cancel)?;
            batch
                .events()
                .map(|event| {
                    cancel.check()?;
                    let summary = render.read(&event, &channel)?;
                    let text = if with_text {
                        document_text(&event, &summary, &mut messages)
                    } else {
                        String::new()
                    };
                    Ok(IndexDocument { summary, text })
                })
                .collect::<Result<Vec<_>, TraceError>>()?
        };
        read += documents.len();
        if documents.is_empty() || !publish(documents)? {
            return Ok(());
        }
    }
}

/// Text of an event read again, with the channel that the event itself names.
#[derive(Debug)]
pub(crate) struct EventText {
    pub(crate) channel: Arc<str>,
    pub(crate) text: String,
}

/// Resolves the text of events of one source, which go from newest to oldest.
///
/// `found` receives the position of each event that still exists.
pub(crate) fn read_texts(
    events: &[&EventSummary],
    cancel: &Cancellation,
    mut found: impl FnMut(usize, EventText),
) -> Result<(), TraceError> {
    let Some(first) = events.first() else {
        return Ok(());
    };
    let channel = &first.channel;
    let mut render = native::SystemProperties::new()?;
    let mut messages = native::Messages::new(channel);
    let mut resolve = |event: &native::Event<'_>, expected: &EventSummary| {
        let channel = if is_file(channel) {
            render.read(event, &[])?.channel
        } else {
            channel.clone()
        };
        let text = document_text(event, expected, &mut messages);
        Ok::<_, TraceError>(EventText { channel, text })
    };
    let source = std::slice::from_ref(channel);
    let mut compare = native::SystemProperties::new()?;
    if is_file(channel) {
        // A file has no direct access by record, so one pass covers all the events.
        let records = || events.iter().map(|event| event.record_id);
        let (oldest, newest) = (records().min(), records().max());
        let xpath = format!(
            "*[System[EventRecordID>={} and EventRecordID<={}]]",
            oldest.unwrap_or_default(),
            newest.unwrap_or_default()
        );
        let mut wanted: HashMap<u64, Vec<usize>> = HashMap::new();
        for (position, event) in events.iter().enumerate() {
            wanted.entry(event.record_id).or_default().push(position);
        }
        let mut missing = events.len();
        let query = native::Query::open(channel, &xpath, false)?;
        while missing > 0 {
            let batch = query.next(BATCH_SIZE, cancel)?;
            if batch.events().len() == 0 {
                break;
            }
            for event in batch.events() {
                cancel.check()?;
                let summary = compare.read(&event, source)?;
                if let Some(positions) = wanted.get_mut(&summary.record_id)
                    && let Some(index) = positions.iter().position(|at| *events[*at] == summary)
                {
                    let position = positions.swap_remove(index);
                    found(position, resolve(&event, &summary)?);
                    missing -= 1;
                }
            }
        }
        return Ok(());
    }
    let query = native::Query::open(channel, "*", false)?;
    let mut previous: Option<u64> = None;
    for (position, expected) in events.iter().enumerate() {
        cancel.check()?;
        let follows = previous.is_some_and(|previous| previous == expected.record_id + 1);
        let direct = follows || query.seek_record(channel, expected.record_id, 0)?;
        previous = None;
        let single;
        let current = if direct {
            &query
        } else {
            let xpath = format!("*[System[EventRecordID={}]]", expected.record_id);
            single = native::Query::open(channel, &xpath, false)?;
            &single
        };
        let batch = current.next(1, cancel)?;
        if let Some(event) = batch.events().next()
            && compare.read(&event, source)? == **expected
        {
            found(position, resolve(&event, expected)?);
            previous = direct.then_some(expected.record_id);
        }
    }
    Ok(())
}

/// Receives the events raised from now on until `cancel` is set and `signal` wakes it.
///
/// `started` runs once with the channels that do not admit a subscription. The
/// text of each document is only resolved if `with_text` is set.
pub(crate) fn watch(
    channels: &[Arc<str>],
    filter: &EventFilter,
    with_text: bool,
    signal: &Signal,
    cancel: &Cancellation,
    started: impl FnOnce(Vec<(Arc<str>, TraceError)>) -> Result<(), TraceError>,
    mut publish: impl FnMut(Vec<IndexDocument>) -> Result<(), TraceError>,
) -> Result<(), TraceError> {
    let xpath = xpath(filter, None)?;
    // Forwarded events carry the name of their original channel, so this one stays alone.
    let (forwarded, local): (Vec<_>, Vec<_>) = channels
        .iter()
        .cloned()
        .partition(|channel| channel.eq_ignore_ascii_case("ForwardedEvents"));
    let mut subscriptions = Vec::new();
    let mut failures = Vec::new();
    for group in local
        .chunks(SUBSCRIPTION_CHANNELS)
        .chain(forwarded.chunks(1))
    {
        cancel.check()?;
        if group.len() > 1
            && let Ok(subscription) =
                native::Query::subscribe(None, &structured_query(group, &xpath), signal)
        {
            subscriptions.push((group, subscription));
            continue;
        }
        // One unsupported channel rejects its whole group.
        for channel in group.chunks(1) {
            match native::Query::subscribe(Some(&channel[0]), &xpath, signal) {
                Ok(subscription) => subscriptions.push((channel, subscription)),
                Err(error) => failures.push((channel[0].clone(), error)),
            }
        }
    }
    if let (true, Some((_, error))) = (subscriptions.is_empty(), failures.first()) {
        return Err(*error);
    }
    tracing::debug!(
        subscriptions = subscriptions.len(),
        failures = failures.len(),
        "live events started"
    );
    started(failures)?;
    let mut render = native::SystemProperties::new()?;
    let mut messages = native::Messages::new("");
    loop {
        signal.wait()?;
        // Checking after the signal is rearmed cannot miss a cancellation.
        cancel.check()?;
        for (group, subscription) in &subscriptions {
            loop {
                let documents = {
                    let batch = subscription.query.next(BATCH_SIZE, cancel)?;
                    batch
                        .events()
                        .map(|event| {
                            let summary = render.read(&event, group)?;
                            let text = if with_text {
                                document_text(&event, &summary, &mut messages)
                            } else {
                                String::new()
                            };
                            Ok(IndexDocument { summary, text })
                        })
                        .collect::<Result<Vec<_>, TraceError>>()?
                };
                if documents.is_empty() {
                    break;
                }
                publish(documents)?;
            }
        }
        thread::sleep(LIVE_INTERVAL);
    }
}

fn structured_query(channels: &[Arc<str>], xpath: &str) -> String {
    let escape = |value: &str| {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let xpath = escape(xpath);
    let mut query = String::from("<QueryList><Query Id=\"0\">");
    for channel in channels {
        query.push_str(&format!(
            "<Select Path=\"{}\">{xpath}</Select>",
            escape(channel)
        ));
    }
    query + "</Query></QueryList>"
}

fn document_text(
    event: &native::Event<'_>,
    summary: &EventSummary,
    messages: &mut native::Messages,
) -> String {
    messages
        .read(event, &summary.provider)
        .or_else(|_| event.xml().map(|xml| data_values(&xml)))
        .unwrap_or_default()
}

/// Reads the events that follow `anchor`, oldest first, for the local index.
///
/// Without an anchor it starts at most `limit` events before the newest one.
/// Returns false without publishing if the channel no longer holds the anchor,
/// which means that it was cleared or has overwritten everything indexed.
pub fn read_new(
    channel: &str,
    anchor: Option<&EventSummary>,
    limit: u64,
    cancel: &Cancellation,
    mut publish: impl FnMut(Vec<IndexDocument>) -> Result<(), TraceError>,
) -> Result<bool, TraceError> {
    let query = native::Query::open(channel, "*", true)?;
    let mut render = native::SystemProperties::new()?;
    let name: [Arc<str>; 1] = [channel.into()];
    if let Some(anchor) = anchor {
        if !query.seek_record(channel, anchor.record_id, 0)? {
            return Ok(false);
        }
        let batch = query.next(1, cancel)?;
        let found = batch
            .events()
            .next()
            .map(|event| render.read(&event, &name));
        if found.transpose()?.as_ref() != Some(anchor) {
            return Ok(false);
        }
    } else {
        query.seek_last(limit);
    }
    let mut messages = native::Messages::new(channel);
    loop {
        let batch = query.next(BATCH_SIZE, cancel)?;
        let documents = batch
            .events()
            .map(|event| {
                cancel.check()?;
                let summary = render.read(&event, &name)?;
                let text = document_text(&event, &summary, &mut messages);
                Ok(IndexDocument { summary, text })
            })
            .collect::<Result<Vec<_>, TraceError>>()?;
        if documents.is_empty() {
            return Ok(true);
        }
        publish(documents)?;
    }
}

/// What Windows declares about a channel, readable even if its events are not.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelProperties {
    /// Purpose of the channel, which decides how it is stored.
    pub kind: ChannelKind,
    /// Windows writes events to it.
    pub enabled: bool,
    /// Provider that declares the channel. Empty for the classic logs.
    pub publisher: String,
    /// Its text can be indexed without exposing it to more readers.
    pub indexable: bool,
}

/// Reads the declaration of a channel. It never changes the configuration.
pub fn channel_properties(channel: &str) -> Result<ChannelProperties, TraceError> {
    let config = native::channel_config(channel)?;
    Ok(ChannelProperties {
        kind: config.kind,
        enabled: config.enabled,
        publisher: config.publisher,
        indexable: may_index(channel) && grants_interactive_read(&config.access),
    })
}

/// Returns the name that a provider declares for display, if it has one.
///
/// `language` is a Windows language identifier, or zero for the one of the user.
/// Windows can answer in another language if it lacks the requested resources.
pub fn publisher_title(publisher: &str, language: u32) -> Result<Option<String>, TraceError> {
    native::publisher_title(publisher, language)
}

/// Returns the number of records in a channel and its oldest record number.
pub fn extent(channel: &str) -> Result<(u64, u64), TraceError> {
    native::extent(channel)
}

/// Reports whether a file readable by the user's own processes would expose no
/// more than Windows does, because every interactive user can read the channel.
///
/// The answer depends on the descriptor of the channel and not on the privileges
/// of this process, so it is the same with and without elevation.
pub fn allows_index(channel: &str) -> Result<bool, TraceError> {
    if !may_index(channel) {
        return Ok(false);
    }
    match channel_properties(channel) {
        Ok(properties) => Ok(properties.indexable),
        Err(error) if error.kind == ErrorKind::AccessDenied => Ok(false),
        Err(error) => Err(error),
    }
}

/// Excludes the sources that are never indexed, whatever their descriptor says.
fn may_index(channel: &str) -> bool {
    // The permissions of a file can differ from those of the channel it came from.
    // Security stays excluded even if a policy has widened its descriptor.
    !is_file(channel) && !channel.eq_ignore_ascii_case("Security")
}

/// Accepts only descriptors that are simple enough to be certain about.
fn grants_interactive_read(sddl: &str) -> bool {
    const READ: u32 = 1;
    let Some((_, dacl)) = sddl.split_once("D:") else {
        return false;
    };
    let dacl = dacl.split("S:").next().unwrap_or_default();
    let mut granted = false;
    for entry in dacl.split('(').skip(1) {
        let fields: Vec<_> = entry.trim_end().trim_end_matches(')').split(';').collect();
        let [kind, flags, rights, _, _, trustee] = fields[..] else {
            return false;
        };
        if kind != "A" {
            // A denial or a conditional entry could take away the access granted elsewhere.
            return false;
        }
        let rights = match rights.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16),
            None => rights.parse(),
        };
        granted |= flags.is_empty()
            && matches!(trustee, "IU" | "AU" | "WD" | "BU")
            && rights.is_ok_and(|rights| rights & READ != 0);
    }
    granted
}

/// Extracts the text that follows the system section, without element names.
fn data_values(xml: &str) -> String {
    let data = xml.split_once("</System>").map_or("", |(_, data)| data);
    let mut text = String::new();
    for piece in data.split('<') {
        let value = piece.split_once('>').map_or("", |(_, value)| value);
        if !value.trim().is_empty() {
            text.push_str(value);
            text.push('\n');
        }
    }
    for (entity, character) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ] {
        text = text.replace(entity, character);
    }
    text
}

/// Reads the selected event again and exposes its detail sections to a callback.
///
/// The callback runs on the invoking thread, after verifying the record's
/// summary against the selection. The borrowed view cannot escape the call.
pub fn with_event<T>(
    selected: &EventSummary,
    cancel: &Cancellation,
    read: impl FnOnce(EventView<'_>) -> T,
) -> Result<T, TraceError> {
    cancel.check()?;
    let xpath = format!("*[System[EventRecordID={}]]", selected.record_id);
    let query = native::Query::open(&selected.channel, &xpath, true)?;
    let mut render = native::SystemProperties::new()?;
    // Record numbers can repeat in a file that gathers several channels.
    loop {
        let batch = query.next(BATCH_SIZE, cancel)?;
        if batch.events().len() == 0 {
            break;
        }
        for event in batch.events() {
            if render.read(&event, std::slice::from_ref(&selected.channel))? == *selected {
                cancel.check()?;
                return Ok(read(EventView { event, selected }));
            }
        }
    }
    Err(TraceError {
        kind: ErrorKind::LogChanged,
        operation: "with_event",
        hresult: None,
        context: "selected record no longer matches the queried event",
    })
}

/// Read-only access to detail sections of one currently owned Windows event.
pub struct EventView<'event> {
    event: native::Event<'event>,
    selected: &'event EventSummary,
}

impl EventView<'_> {
    /// Resolves the local or forwarded message using Windows publisher resources.
    pub fn message(&self) -> Result<String, TraceError> {
        native::Messages::new(&self.selected.channel).read(&self.event, &self.selected.provider)
    }

    /// Resolves the name of the task category, if the publisher declares it.
    pub fn task(&self) -> Result<String, TraceError> {
        native::Messages::new(&self.selected.channel).task(&self.event, &self.selected.provider)
    }

    /// Renders the complete event XML from the native event handle.
    pub fn xml(&self) -> Result<String, TraceError> {
        self.event.xml()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_filters_and_position_form_one_native_predicate() {
        let filter = EventFilter {
            event_id: Some(41),
            level: Some(1),
            ..Default::default()
        };
        assert_eq!(xpath(&EventFilter::default(), None).unwrap(), "*");
        assert_eq!(
            xpath(&filter, None).unwrap(),
            "*[System[EventID=41 and Level=1]]"
        );
        assert_eq!(
            xpath(&filter, Some(488)).unwrap(),
            "*[System[EventID=41 and Level=1 and EventRecordID<=488]]"
        );
        assert_eq!(
            structured_query(&["A&B/x".into(), "C".into()], "*[a<'1']"),
            "<QueryList><Query Id=\"0\"><Select Path=\"A&amp;B/x\">*[a&lt;'1']</Select><Select Path=\"C\">*[a&lt;'1']</Select></Query></QueryList>"
        );
    }

    #[test]
    fn text_values_cannot_leave_their_xpath_literal() {
        let filter = |provider: &str| EventFilter {
            provider: Some(provider.into()),
            from: Some(EventTime::from_filetime(5).unwrap()),
            ..Default::default()
        };
        let xpath = |provider| super::xpath(&filter(provider), None);
        assert_eq!(
            xpath("O'Neil] or *").unwrap(),
            "*[System[Provider[@Name=\"O'Neil] or *\"] and TimeCreated[@SystemTime>='1601-01-01T00:00:00.0000005Z']]]"
        );
        assert_eq!(xpath("'\"").unwrap_err().kind, ErrorKind::InvalidQuery);
    }

    #[test]
    fn only_channels_open_to_interactive_users_can_be_indexed() {
        for (sddl, expected) in [
            (
                "O:BAG:SYD:(A;;0xf0007;;;SY)(A;;0x7;;;BA)(A;;0x1;;;IU)",
                true,
            ),
            ("O:BAG:SYD:(A;;0x7;;;BA)(A;;3;;;AU)S:(ML;;NR;;;ME)", true),
            // Default descriptor of the Security log.
            (
                "O:BAG:SYD:(A;;0xf0005;;;SY)(A;;0x5;;;BA)(A;;0x1;;;S-1-5-32-573)",
                false,
            ),
            // Write access alone, a denial, inheritance only, and unknown shapes.
            ("D:(A;;0x2;;;IU)", false),
            ("D:(D;;0x1;;;IU)(A;;0x1;;;IU)", false),
            ("D:(A;IO;0x1;;;IU)", false),
            ("D:(A;;GR;;;IU)", false),
            ("O:BAG:SYS:(ML;;NR;;;IU)", false),
            ("", false),
        ] {
            assert_eq!(grants_interactive_read(sddl), expected, "{sddl}");
        }
        assert!(!allows_index("security").unwrap());
    }

    #[test]
    fn event_data_is_indexed_without_markup() {
        let xml = "<Event><System><Computer>PC</Computer></System><EventData><Data Name='a'>x &amp;lt; y</Data><Data/><Data>0x5</Data></EventData></Event>";
        assert_eq!(data_values(xml), "x &lt; y\n0x5\n");
        assert_eq!(data_values("<Event/>"), "");
    }
}
