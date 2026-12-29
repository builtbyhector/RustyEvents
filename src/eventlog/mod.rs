//! Synchronous, cancellable access to local Windows Event Log channels.
//!
//! Call these functions off the UI thread. Only owned Rust values leave this
//! module. Windows handles and borrowed render buffers are confined to calls.

mod native;

use crate::domain::{
    Cancellation, ErrorKind, EventFilter, EventSummary, EventTime, IndexDocument, TraceError,
};

/// Maximum number of summaries delivered per page.
pub const PAGE_SIZE: usize = 512;

/// Local channel names shown even while discovery is pending.
pub const PRIMARY_CHANNELS: [&str; 3] = ["System", "Application", "Security"];

/// A native channel query with typed predicates and an opaque pagination cursor.
#[derive(Clone, Debug)]
pub struct PageRequest {
    channel: String,
    filter: EventFilter,
    cursor: Option<PageCursor>,
}

impl PageRequest {
    /// Starts a traversal of one channel in newest-first record order.
    pub fn first(channel: impl Into<String>, filter: EventFilter) -> Self {
        Self {
            channel: channel.into(),
            filter,
            cursor: None,
        }
    }

    /// Continues this channel and filter using a cursor returned for this traversal.
    pub fn resume(&self, cursor: PageCursor) -> Self {
        Self {
            cursor: Some(cursor),
            ..self.clone()
        }
    }

    /// Returns the channel whose record IDs scope this request.
    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// Reports whether incoming batches are in ascending record order.
    pub fn ascending(&self) -> bool {
        self.cursor.is_some_and(|cursor| cursor.newer)
    }

    /// Returns the predicates shared by every page of this traversal.
    pub fn filter(&self) -> &EventFilter {
        &self.filter
    }

    /// Returns the inclusive record range that the cursor leaves to read.
    pub(crate) fn record_range(&self) -> (u64, u64) {
        match self.cursor {
            None => (0, u64::MAX),
            Some(cursor) if cursor.newer => (cursor.boundary.saturating_add(1), cursor.ceiling),
            Some(cursor) => (0, cursor.boundary.saturating_sub(1)),
        }
    }

    pub(crate) fn edges(&self, records: Option<(u64, u64)>, more: bool) -> PageEdges {
        page_edges(self.cursor, records, more)
    }

    fn open(&self) -> Result<native::Query, TraceError> {
        if let Some(cursor) = self.cursor {
            // Seeking skips the records that a boundary predicate makes Windows evaluate.
            let query = native::Query::open(&self.channel, &self.xpath(false)?, cursor.newer)?;
            if query.seek_record(&self.channel, cursor.boundary, 1)? {
                return Ok(query);
            }
        }
        // The boundary record may have been overwritten since the previous page.
        native::Query::open(&self.channel, &self.xpath(true)?, self.ascending())
    }

    fn xpath(&self, boundary: bool) -> Result<String, TraceError> {
        let mut terms = Vec::new();
        if let Some(id) = self.filter.event_id {
            terms.push(format!("EventID={id}"));
        }
        if let Some(level) = self.filter.level {
            terms.push(format!("Level={level}"));
        }
        if let Some(provider) = &self.filter.provider {
            terms.push(format!("Provider[@Name={}]", xpath_literal(provider)?));
        }
        if let Some(computer) = &self.filter.computer {
            terms.push(format!("Computer={}", xpath_literal(computer)?));
        }
        for (operator, bound) in [(">=", self.filter.from), ("<", self.filter.until)] {
            if let Some(time) = bound {
                terms.push(format!(
                    "TimeCreated[@SystemTime{operator}'{}']",
                    system_time(time)
                ));
            }
        }
        if let Some(cursor) = self.cursor {
            if boundary {
                let operator = if cursor.newer { '>' } else { '<' };
                terms.push(format!("EventRecordID{operator}{}", cursor.boundary));
            }
            if cursor.newer {
                terms.push(format!("EventRecordID<={}", cursor.ceiling));
            }
        }
        Ok(if terms.is_empty() {
            "*".into()
        } else {
            format!("*[System[{}]]", terms.join(" and "))
        })
    }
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

/// A position scoped to one channel and filter traversal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageCursor {
    boundary: u64,
    ceiling: u64,
    newer: bool,
}

/// Adjacent page positions following successful completion of the native query.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PageEdges {
    /// Starts with the closest records older than the current page.
    pub older: Option<PageCursor>,
    /// Starts with the closest records newer than the current page.
    pub newer: Option<PageCursor>,
}

/// Enumerates local channel names. Inclusion does not imply read access.
pub fn enumerate_channels(cancel: &Cancellation) -> Result<Vec<String>, TraceError> {
    let mut channels = native::channels(cancel)?;
    channels.sort_by_cached_key(|name| name.to_ascii_lowercase());
    Ok(channels)
}

/// Reads at most one page and calls `publish` after each batch, in query order.
///
/// The callback may apply backpressure or return an error to stop the read.
/// A page can already have emitted rows when a subsequent native read fails.
pub fn read_page(
    request: &PageRequest,
    cancel: &Cancellation,
    mut publish: impl FnMut(Vec<EventSummary>) -> Result<(), TraceError>,
) -> Result<PageEdges, TraceError> {
    cancel.check()?;
    let query = request.open()?;
    let mut render = native::SystemProperties::new()?;
    let mut first = None;
    let mut last = None;
    let mut total = 0;
    while total < PAGE_SIZE {
        let count = (PAGE_SIZE - total).min(native::BATCH_SIZE);
        let summaries = {
            let batch = query.next(count, cancel)?;
            batch
                .events()
                .map(|event| {
                    cancel.check()?;
                    render.read(&event)
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        let Some(start) = summaries.first() else {
            break;
        };
        first.get_or_insert(start.record_id);
        last = summaries.last().map(|event| event.record_id);
        total += summaries.len();
        publish(summaries)?;
    }
    let more = total == PAGE_SIZE && query.next(1, cancel)?.events().len() == 1;
    cancel.check()?;
    Ok(request.edges(first.zip(last), more))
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
    if let Some(anchor) = anchor {
        if !query.seek_record(channel, anchor.record_id, 0)? {
            return Ok(false);
        }
        let batch = query.next(1, cancel)?;
        let found = batch.events().next().map(|event| render.read(&event));
        if found.transpose()?.as_ref() != Some(anchor) {
            return Ok(false);
        }
    } else {
        query.seek_last(limit);
    }
    let mut messages = native::Messages::new();
    loop {
        let batch = query.next(native::BATCH_SIZE, cancel)?;
        let documents = batch
            .events()
            .map(|event| {
                cancel.check()?;
                let summary = render.read(&event)?;
                let text = messages
                    .read(&event, &summary.provider)
                    .or_else(|_| event.xml().map(|xml| data_values(&xml)))
                    .unwrap_or_default();
                Ok(IndexDocument { summary, text })
            })
            .collect::<Result<Vec<_>, TraceError>>()?;
        if documents.is_empty() {
            return Ok(true);
        }
        publish(documents)?;
    }
}

/// Returns the number of records in a channel and its oldest record number.
pub fn extent(channel: &str) -> Result<(u64, u64), TraceError> {
    native::extent(channel)
}

/// Reports whether a file readable by the user's own processes would expose no
/// more than Windows does, because every interactive user can read the channel.
pub fn allows_index(channel: &str) -> Result<bool, TraceError> {
    // Security stays excluded even if a policy has widened its descriptor.
    if channel.eq_ignore_ascii_case("Security") {
        return Ok(false);
    }
    match native::channel_access(channel) {
        Ok(sddl) => Ok(grants_interactive_read(&sddl)),
        Err(error) if error.kind == ErrorKind::AccessDenied => Ok(false),
        Err(error) => Err(error),
    }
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

/// Returns the oldest record that the channel still holds.
pub fn oldest_record(channel: &str, cancel: &Cancellation) -> Result<Option<u64>, TraceError> {
    let query = native::Query::open(channel, "*", true)?;
    let batch = query.next(1, cancel)?;
    let Some(event) = batch.events().next() else {
        return Ok(None);
    };
    Ok(Some(
        native::SystemProperties::new()?.read(&event)?.record_id,
    ))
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

fn page_edges(cursor: Option<PageCursor>, records: Option<(u64, u64)>, more: bool) -> PageEdges {
    let Some((first, last)) = records else {
        return PageEdges::default();
    };
    let ceiling = cursor.map_or(first, |cursor| cursor.ceiling);
    let (oldest, newest, older, newer) = match cursor {
        Some(cursor) if cursor.newer => (first, last, true, more),
        Some(_) => (last, first, more, true),
        None => (last, first, more, false),
    };
    PageEdges {
        older: older.then_some(PageCursor {
            boundary: oldest,
            ceiling,
            newer: false,
        }),
        newer: newer.then_some(PageCursor {
            boundary: newest,
            ceiling,
            newer: true,
        }),
    }
}

/// Reads the selected event again and exposes its detail sections to a callback.
///
/// The callback runs on the invoking thread, after verifying the record's
/// summary against the selection. The borrowed view cannot escape the call.
pub fn with_event<T>(
    channel: &str,
    selected: &EventSummary,
    cancel: &Cancellation,
    read: impl FnOnce(EventView<'_>) -> T,
) -> Result<T, TraceError> {
    cancel.check()?;
    let xpath = format!("*[System[EventRecordID={}]]", selected.record_id);
    let query = native::Query::open(channel, &xpath, true)?;
    let batch = query.next(1, cancel)?;
    if let Some(event) = batch.events().next()
        && native::SystemProperties::new()?.read(&event)? == *selected
    {
        cancel.check()?;
        return Ok(read(EventView {
            event,
            provider: &selected.provider,
        }));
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
    provider: &'event str,
}

impl EventView<'_> {
    /// Resolves the local or forwarded message using Windows publisher resources.
    pub fn message(&self) -> Result<String, TraceError> {
        native::Messages::new().read(&self.event, self.provider)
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
    fn typed_filters_and_cursor_form_one_native_predicate() {
        let request = PageRequest::first(
            "System",
            EventFilter {
                event_id: Some(41),
                level: Some(1),
                ..Default::default()
            },
        );
        let xpath = |request: &PageRequest| request.xpath(true).unwrap();
        assert_eq!(xpath(&request), "*[System[EventID=41 and Level=1]]");
        let edges = page_edges(None, Some((1000, 489)), true);
        let next = request.resume(edges.older.unwrap());
        assert_eq!(
            xpath(&next),
            "*[System[EventID=41 and Level=1 and EventRecordID<489]]"
        );
        assert_eq!(
            next.xpath(false).unwrap(),
            "*[System[EventID=41 and Level=1]]"
        );
        assert_eq!(next.record_range(), (0, 488));
        assert!(!next.ascending());
        let edges = page_edges(next.cursor, Some((488, 15)), false);
        let previous = request.resume(edges.newer.unwrap());
        assert!(previous.ascending());
        assert_eq!(
            xpath(&previous),
            "*[System[EventID=41 and Level=1 and EventRecordID>488 and EventRecordID<=1000]]"
        );
        assert_eq!(previous.record_range(), (489, 1000));
    }

    #[test]
    fn text_values_cannot_leave_their_xpath_literal() {
        let filter = |provider: &str| EventFilter {
            provider: Some(provider.into()),
            from: Some(EventTime::from_filetime(5).unwrap()),
            ..Default::default()
        };
        let xpath = |provider| PageRequest::first("System", filter(provider)).xpath(true);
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
