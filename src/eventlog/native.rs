//! Win32 ABI boundary. Handles and borrowed output buffers stay on their owner thread.

#![allow(unsafe_code)]

use std::{
    collections::HashMap,
    marker::PhantomData,
    mem::size_of,
    rc::Rc,
    slice,
    time::{Duration, Instant},
};

use windows::{
    Win32::{Foundation::*, System::EventLog::*},
    core::{Error, HRESULT, PCWSTR},
};

use crate::domain::{Cancellation, ErrorKind, EventSummary, EventTime, TraceError};

pub(super) const BATCH_SIZE: usize = 64;
const MAX_BUFFER_BYTES: usize = 1024 * 1024;
const NEXT_TIMEOUT_MS: u32 = 250;
/// Publisher handles map message resources, so an indexing run keeps a bounded set.
const MAX_PUBLISHERS: usize = 64;
const NEXT_RETRY_BUDGET: Duration = Duration::from_secs(10);

struct Handle(EVT_HANDLE, PhantomData<Rc<()>>);

impl Handle {
    fn new(raw: EVT_HANDLE) -> Self {
        Self(raw, PhantomData)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns this successful native handle exactly once.
        close(self.0);
    }
}

fn close(raw: EVT_HANDLE) {
    // SAFETY: called only for owned handles, separately from any native read.
    if let Err(error) = unsafe { EvtClose(raw) } {
        tracing::warn!(hresult = error.code().0, "EvtClose failed");
    }
}

fn matches_code(error: &Error, code: WIN32_ERROR) -> bool {
    error.code() == HRESULT::from_win32(code.0)
}

fn failure(operation: &'static str, error: Error) -> TraceError {
    let kind = match error.code() {
        code if code == HRESULT::from_win32(ERROR_ACCESS_DENIED.0)
            || code == HRESULT::from_win32(ERROR_PRIVILEGE_NOT_HELD.0) =>
        {
            ErrorKind::AccessDenied
        }
        code if code == HRESULT::from_win32(ERROR_EVT_CHANNEL_NOT_FOUND.0) => {
            ErrorKind::ChannelNotFound
        }
        code if code == HRESULT::from_win32(ERROR_EVT_INVALID_QUERY.0)
            || code == HRESULT::from_win32(ERROR_EVT_FILTER_UNSUPPORTEDOP.0)
            || code
                == HRESULT::from_win32(
                    ERROR_EVT_INVALID_OPERATION_OVER_ENABLED_DIRECT_CHANNEL.0,
                ) =>
        {
            ErrorKind::InvalidQuery
        }
        code if code == HRESULT::from_win32(ERROR_EVT_QUERY_RESULT_STALE.0)
            || code == HRESULT::from_win32(ERROR_EVT_QUERY_RESULT_INVALID_POSITION.0) =>
        {
            ErrorKind::LogChanged
        }
        code if code == HRESULT::from_win32(ERROR_TIMEOUT.0) => ErrorKind::TimedOut,
        _ => ErrorKind::Native,
    };
    TraceError {
        kind,
        operation,
        hresult: Some(error.code().0),
        context: "Windows Event Log API call failed",
    }
}

fn invalid(operation: &'static str, context: &'static str) -> TraceError {
    TraceError {
        kind: ErrorKind::InvalidData,
        operation,
        hresult: None,
        context,
    }
}

fn input_wide(value: &str, operation: &'static str) -> Result<Vec<u16>, TraceError> {
    if value.contains('\0') {
        return Err(invalid(operation, "embedded NUL in native string argument"));
    }
    Ok(value.encode_utf16().chain([0]).collect())
}

fn output_wide(buffer: &[u16], operation: &'static str) -> Result<String, TraceError> {
    let end = buffer
        .iter()
        .position(|&word| word == 0)
        .ok_or_else(|| invalid(operation, "unterminated UTF-16 output"))?;
    Ok(String::from_utf16_lossy(&buffer[..end]))
}

fn wide_buffer(units: usize, operation: &'static str) -> Result<Vec<u16>, TraceError> {
    if units == 0 || units > MAX_BUFFER_BYTES / size_of::<u16>() {
        return Err(invalid(
            operation,
            "native text size outside the supported range",
        ));
    }
    Ok(vec![0; units])
}

pub(super) fn channels(cancel: &Cancellation) -> Result<Vec<String>, TraceError> {
    cancel.check()?;
    // SAFETY: NULL selects the local machine and flags are reserved.
    let enumeration = Handle::new(
        unsafe { EvtOpenChannelEnum(None, 0) }
            .map_err(|error| failure("EvtOpenChannelEnum", error))?,
    );
    let mut buffer = vec![0u16; 512];
    let mut channels = Vec::new();
    loop {
        cancel.check()?;
        let mut used = 0;
        // SAFETY: the handle is live and both output buffers are writable.
        let result = unsafe { EvtNextChannelPath(enumeration.0, Some(&mut buffer), &mut used) };
        match result {
            Ok(()) => {
                let path = buffer
                    .get(..used as usize)
                    .ok_or_else(|| invalid("EvtNextChannelPath", "invalid channel path length"))?;
                channels.push(output_wide(path, "EvtNextChannelPath")?);
            }
            Err(error) if matches_code(&error, ERROR_INSUFFICIENT_BUFFER) => {
                buffer = wide_buffer(used as usize, "EvtNextChannelPath")?;
            }
            Err(error) if matches_code(&error, ERROR_NO_MORE_ITEMS) => return Ok(channels),
            Err(error) => return Err(failure("EvtNextChannelPath", error)),
        }
    }
}

/// Returns the number of records in a channel and its oldest record number.
pub(super) fn extent(channel: &str) -> Result<(u64, u64), TraceError> {
    let operation = "EvtGetLogInfo";
    let name = input_wide(channel, "EvtOpenLog")?;
    // SAFETY: local session and NUL-terminated name.
    let log = unsafe { EvtOpenLog(None, PCWSTR(name.as_ptr()), EvtOpenChannelPath.0) }
        .map(Handle::new)
        .map_err(|error| failure("EvtOpenLog", error))?;
    let number = |property| {
        let mut value = EVT_VARIANT::default();
        let mut used = 0;
        // SAFETY: the handle is live and the buffer is exactly one writable variant,
        // which is all that a scalar property needs.
        unsafe {
            EvtGetLogInfo(
                log.0,
                property,
                size_of::<EVT_VARIANT>() as u32,
                Some(&mut value),
                &mut used,
            )
        }
        .map_err(|error| failure(operation, error))?;
        match value.Type {
            // An empty log has no oldest record.
            kind if kind == EvtVarTypeNull.0 as u32 => Ok(0),
            // SAFETY: the tag was checked, so UInt64Val is the initialized member.
            kind if kind == EvtVarTypeUInt64.0 as u32 => Ok(unsafe { value.Anonymous.UInt64Val }),
            _ => Err(invalid(operation, "unexpected log property type")),
        }
    };
    Ok((
        number(EvtLogNumberOfLogRecords)?,
        number(EvtLogOldestRecordNumber)?,
    ))
}

/// Returns the channel's access descriptor in SDDL form.
pub(super) fn channel_access(channel: &str) -> Result<String, TraceError> {
    let operation = "EvtGetChannelConfigProperty";
    let name = input_wide(channel, "EvtOpenChannelConfig")?;
    // SAFETY: local session, NUL-terminated name and reserved flags.
    let config = unsafe { EvtOpenChannelConfig(None, PCWSTR(name.as_ptr()), 0) }
        .map(Handle::new)
        .map_err(|error| failure("EvtOpenChannelConfig", error))?;
    // The call writes an aligned EVT_VARIANT followed by the string it points to.
    let mut buffer = vec![0u64; 512];
    let bytes = buffer.len() * size_of::<u64>();
    let mut used = 0;
    // SAFETY: the handle is live and the aligned allocation is writable for `bytes`.
    unsafe {
        EvtGetChannelConfigProperty(
            config.0,
            EvtChannelConfigAccess,
            0,
            bytes as u32,
            Some(buffer.as_mut_ptr().cast()),
            &mut used,
        )
    }
    .map_err(|error| failure(operation, error))?;
    // SAFETY: the successful call initialized one variant at the start of the allocation.
    let value = unsafe { &*buffer.as_ptr().cast::<EVT_VARIANT>() };
    if value.Type != EvtVarTypeString.0 as u32 {
        return Err(invalid(operation, "unexpected channel property type"));
    }
    // SAFETY: the tag was checked, so StringVal is the initialized member.
    let string = unsafe { value.Anonymous.StringVal };
    let offset = (string.0 as usize)
        .checked_sub(buffer.as_ptr() as usize)
        .filter(|offset| *offset < bytes && offset % 2 == 0)
        .ok_or_else(|| invalid(operation, "channel property outside the output buffer"))?;
    // SAFETY: the checked offset lies in the allocation, which bounds the length.
    let words = unsafe {
        slice::from_raw_parts(
            buffer.as_ptr().cast::<u8>().add(offset).cast::<u16>(),
            (bytes - offset) / size_of::<u16>(),
        )
    };
    output_wide(words, operation)
}

pub(super) struct Query(Handle);

impl Query {
    pub(super) fn open(channel: &str, xpath: &str, forward: bool) -> Result<Self, TraceError> {
        let channel = input_wide(channel, "EvtQuery")?;
        let xpath = input_wide(xpath, "EvtQuery")?;
        let direction = if forward {
            EvtQueryForwardDirection
        } else {
            EvtQueryReverseDirection
        };
        // SAFETY: the strings are NUL-terminated and live for the call. Only channel reads are requested.
        let handle = unsafe {
            EvtQuery(
                None,
                PCWSTR(channel.as_ptr()),
                PCWSTR(xpath.as_ptr()),
                EvtQueryChannelPath.0 | direction.0,
            )
        }
        .map_err(|error| failure("EvtQuery", error))?;
        Ok(Self(Handle::new(handle)))
    }

    /// Positions the result set `offset` events from a record in this query's direction.
    ///
    /// Returns false if Windows cannot find the record, which leaves the
    /// position unspecified. The caller then has to open another query.
    pub(super) fn seek_record(
        &self,
        channel: &str,
        record_id: u64,
        offset: i64,
    ) -> Result<bool, TraceError> {
        if channel.contains(['\'', '&', '<']) {
            return Ok(false);
        }
        let xml = input_wide(
            &format!(
                "<BookmarkList><Bookmark Channel='{channel}' RecordId='{record_id}' IsCurrent='true'/></BookmarkList>"
            ),
            "EvtCreateBookmark",
        )?;
        // SAFETY: the bookmark XML is NUL-terminated and lives for the call.
        let bookmark = unsafe { EvtCreateBookmark(PCWSTR(xml.as_ptr())) }
            .map(Handle::new)
            .map_err(|error| failure("EvtCreateBookmark", error))?;
        // SAFETY: both handles are live and the query stays on its opening thread.
        let result = unsafe {
            EvtSeek(
                self.0.0,
                offset,
                Some(bookmark.0),
                None,
                EvtSeekRelativeToBookmark.0 | EvtSeekStrict.0,
            )
        };
        Ok(result.is_ok())
    }

    /// Leaves at most `count` events to read in a forward query.
    pub(super) fn seek_last(&self, count: u64) {
        let offset = i64::try_from(count.saturating_sub(1)).unwrap_or(i64::MAX);
        // SAFETY: the query is live on its opening thread. No bookmark is needed from the end.
        let result = unsafe { EvtSeek(self.0.0, -offset, None, None, EvtSeekRelativeToLast.0) };
        // An empty channel has no last event. Reading from the start stays correct.
        if let Err(error) = result {
            tracing::debug!(hresult = error.code().0, "EvtSeek from the end failed");
        }
    }

    pub(super) fn next(
        &self,
        count: usize,
        cancel: &Cancellation,
    ) -> Result<Batch<'_>, TraceError> {
        let started = Instant::now();
        loop {
            cancel.check()?;
            let mut batch = Batch {
                slots: [0; BATCH_SIZE],
                len: 0,
                parent: PhantomData,
            };
            let mut returned = 0;
            // SAFETY: the result set is live on its opening thread. The slice and
            // returned count provide writable storage for all native outputs.
            let result = unsafe {
                EvtNext(
                    self.0.0,
                    &mut batch.slots[..count],
                    NEXT_TIMEOUT_MS,
                    0,
                    &mut returned,
                )
            };
            match result {
                Ok(())
                    if (1..=count).contains(&(returned as usize))
                        && batch.slots[..returned as usize].iter().all(|raw| *raw != 0) =>
                {
                    batch.len = returned as usize;
                    return Ok(batch);
                }
                Ok(()) => return Err(invalid("EvtNext", "invalid event handle count")),
                Err(error) if matches_code(&error, ERROR_NO_MORE_ITEMS) => return Ok(batch),
                Err(error)
                    if matches_code(&error, ERROR_TIMEOUT)
                        && returned == 0
                        && batch.slots.iter().all(|raw| *raw == 0)
                        && started.elapsed() < NEXT_RETRY_BUDGET => {}
                Err(error) => {
                    cancel.check()?;
                    return Err(failure("EvtNext", error));
                }
            }
        }
    }
}

pub(super) struct Batch<'query> {
    slots: [isize; BATCH_SIZE],
    len: usize,
    parent: PhantomData<&'query Query>,
}

impl Batch<'_> {
    pub(super) fn events(&self) -> impl ExactSizeIterator<Item = Event<'_>> {
        self.slots[..self.len]
            .iter()
            .map(|&raw| Event(EVT_HANDLE(raw), PhantomData))
    }
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        // Inspect all slots so a partially populated output also gets closed.
        for &raw in self.slots.iter().filter(|&&raw| raw != 0) {
            close(EVT_HANDLE(raw));
        }
    }
}

pub(super) struct Event<'batch>(EVT_HANDLE, PhantomData<&'batch Handle>);

pub(super) struct SystemProperties {
    context: Handle,
    // EvtRender writes an aligned EVT_VARIANT array followed by pointed-to data.
    buffer: Vec<u64>,
}

impl SystemProperties {
    pub(super) fn new() -> Result<Self, TraceError> {
        // SAFETY: system rendering requires no caller-supplied XPath array.
        let context = unsafe { EvtCreateRenderContext(None, EvtRenderContextSystem.0) }
            .map_err(|error| failure("EvtCreateRenderContext", error))?;
        Ok(Self {
            context: Handle::new(context),
            buffer: vec![0; 512],
        })
    }

    pub(super) fn read(&mut self, event: &Event<'_>) -> Result<EventSummary, TraceError> {
        let operation = "EvtRender(System)";
        let mut used = 0;
        let mut count = 0;
        loop {
            // SAFETY: both handles are live, and the initialized u64 allocation
            // provides sufficient alignment and a writable byte range.
            let result = unsafe {
                EvtRender(
                    Some(self.context.0),
                    event.0,
                    EvtRenderEventValues.0,
                    (self.buffer.len() * size_of::<u64>()) as u32,
                    Some(self.buffer.as_mut_ptr().cast()),
                    &mut used,
                    &mut count,
                )
            };
            match result {
                Ok(()) => break,
                Err(error)
                    if matches_code(&error, ERROR_INSUFFICIENT_BUFFER)
                        && (used as usize) > self.buffer.len() * size_of::<u64>()
                        && (used as usize) <= MAX_BUFFER_BYTES =>
                {
                    self.buffer
                        .resize((used as usize).div_ceil(size_of::<u64>()), 0);
                }
                Err(error) => return Err(failure(operation, error)),
            }
        }

        let count = count as usize;
        let used = used as usize;
        let values_bytes = count.saturating_mul(size_of::<EVT_VARIANT>());
        if count != EvtSystemPropertyIdEND.0 as usize
            || used < values_bytes
            || used > self.buffer.len() * size_of::<u64>()
        {
            return Err(invalid(operation, "invalid system property buffer bounds"));
        }
        // SAFETY: the successful call initialized all count variants. Their bytes
        // lie in the aligned allocation. The variants are borrowed until decoding ends.
        let values =
            unsafe { slice::from_raw_parts(self.buffer.as_ptr().cast::<EVT_VARIANT>(), count) };
        let property = |id: EVT_SYSTEM_PROPERTY_ID, kind: EVT_VARIANT_TYPE| {
            let value = &values[id.0 as usize];
            if value.Type == EvtVarTypeNull.0 as u32 {
                Ok(None)
            } else if value.Type == kind.0 as u32 {
                Ok(Some(&value.Anonymous))
            } else {
                Err(invalid(operation, "unexpected system property type"))
            }
        };

        let record_id = property(EvtSystemEventRecordId, EvtVarTypeUInt64)?
            .ok_or_else(|| invalid(operation, "missing event record identifier"))?;
        let event_id = property(EvtSystemEventID, EvtVarTypeUInt16)?
            .ok_or_else(|| invalid(operation, "missing event identifier"))?;
        let provider = property(EvtSystemProviderName, EvtVarTypeString)?
            .ok_or_else(|| invalid(operation, "missing event publisher"))?;
        let level = property(EvtSystemLevel, EvtVarTypeByte)?;
        let time = property(EvtSystemTimeCreated, EvtVarTypeFileTime)?;
        let computer = property(EvtSystemComputer, EvtVarTypeString)?
            .ok_or_else(|| invalid(operation, "missing event computer"))?;

        // SAFETY: each union member matches the exact checked scalar tag.
        let (record_id, event_id, provider, level, time, computer) = unsafe {
            (
                record_id.UInt64Val,
                event_id.UInt16Val,
                provider.StringVal,
                level.map(|v| v.ByteVal),
                time.map(|v| v.FileTimeVal),
                computer.StringVal,
            )
        };
        let string = |value: PCWSTR| {
            let offset = (value.0 as usize)
                .checked_sub(self.buffer.as_ptr() as usize)
                .filter(|offset| *offset >= values_bytes && *offset < used && offset % 2 == 0)
                .ok_or_else(|| invalid(operation, "event string outside the output buffer"))?;
            // SAFETY: the pointer is derived from the allocation, with a checked
            // aligned offset and a length bounded by the bytes returned by Windows.
            let words = unsafe {
                slice::from_raw_parts(
                    self.buffer.as_ptr().cast::<u8>().add(offset).cast::<u16>(),
                    (used - offset) / size_of::<u16>(),
                )
            };
            output_wide(words, operation).map(String::into_boxed_str)
        };
        Ok(EventSummary {
            record_id,
            event_id,
            provider: string(provider)?,
            level,
            time: time
                .map(|ticks| {
                    EventTime::from_filetime(ticks)
                        .ok_or_else(|| invalid(operation, "event time outside the supported range"))
                })
                .transpose()?,
            computer: string(computer)?,
        })
    }
}

/// Publisher handles and an output buffer reused between messages on one thread.
pub(super) struct Messages {
    publishers: HashMap<Box<str>, Result<Handle, TraceError>>,
    buffer: Vec<u16>,
}

impl Messages {
    pub(super) fn new() -> Self {
        Self {
            publishers: HashMap::new(),
            buffer: vec![0; 2048],
        }
    }

    pub(super) fn read(&mut self, event: &Event<'_>, provider: &str) -> Result<String, TraceError> {
        if !self.publishers.contains_key(provider) {
            if self.publishers.len() == MAX_PUBLISHERS {
                self.publishers.clear();
            }
            self.publishers
                .insert(provider.into(), open_publisher(provider));
        }
        let local = match &self.publishers[provider] {
            Ok(metadata) => event.format_message(Some(metadata.0), &mut self.buffer),
            Err(error) => Err(*error),
        };
        local.or_else(|mut error| {
            // Forwarded events can carry their own rendered text without publisher resources.
            event.format_message(None, &mut self.buffer).map_err(|_| {
                if error.kind == ErrorKind::Native {
                    error.kind = ErrorKind::MessageUnavailable;
                }
                error
            })
        })
    }
}

fn open_publisher(provider: &str) -> Result<Handle, TraceError> {
    let name = input_wide(provider, "EvtOpenPublisherMetadata")?;
    // SAFETY: local session, valid NUL-terminated publisher name, system locale, reserved flags.
    unsafe { EvtOpenPublisherMetadata(None, PCWSTR(name.as_ptr()), PCWSTR::null(), 0, 0) }
        .map(Handle::new)
        .map_err(|error| failure("EvtOpenPublisherMetadata", error))
}

impl Event<'_> {
    pub(super) fn xml(&self) -> Result<String, TraceError> {
        let operation = "EvtRender(XML)";
        let mut used = 0;
        let mut count = 0;
        // SAFETY: XML requires no render context. NULL/0 requests the size in bytes.
        let size = unsafe {
            EvtRender(
                None,
                self.0,
                EvtRenderEventXml.0,
                0,
                None,
                &mut used,
                &mut count,
            )
        };
        expect_size(size, operation)?;
        if used % size_of::<u16>() as u32 != 0 {
            return Err(invalid(operation, "unaligned XML byte count"));
        }
        let mut buffer = wide_buffer(used as usize / size_of::<u16>(), operation)?;
        // SAFETY: the live event and the allocated UTF-16 buffer match the size requested.
        unsafe {
            EvtRender(
                None,
                self.0,
                EvtRenderEventXml.0,
                used,
                Some(buffer.as_mut_ptr().cast()),
                &mut used,
                &mut count,
            )
        }
        .map_err(|error| failure(operation, error))?;
        let words = returned_text(&buffer, used as usize / size_of::<u16>(), operation)?;
        output_wide(words, operation)
    }

    fn format_message(
        &self,
        metadata: Option<EVT_HANDLE>,
        buffer: &mut Vec<u16>,
    ) -> Result<String, TraceError> {
        let operation = "EvtFormatMessage";
        loop {
            let mut used = 0;
            // SAFETY: the caller holds the event and any metadata for the whole call.
            // The output slice is writable for its full length in UTF-16 units.
            let result = unsafe {
                EvtFormatMessage(
                    metadata,
                    Some(self.0),
                    0,
                    None,
                    EvtFormatMessageEvent.0,
                    Some(buffer.as_mut_slice()),
                    &mut used,
                )
            };
            match result {
                Ok(()) => {
                    return output_wide(
                        returned_text(buffer, used as usize, operation)?,
                        operation,
                    );
                }
                Err(error)
                    if matches_code(&error, ERROR_INSUFFICIENT_BUFFER)
                        && used as usize > buffer.len() =>
                {
                    *buffer = wide_buffer(used as usize, operation)?;
                }
                Err(error) => return Err(failure(operation, error)),
            }
        }
    }
}

fn expect_size(
    result: windows::core::Result<()>,
    operation: &'static str,
) -> Result<(), TraceError> {
    match result {
        Err(error) if matches_code(&error, ERROR_INSUFFICIENT_BUFFER) => Ok(()),
        Err(error) => Err(failure(operation, error)),
        Ok(()) => Err(invalid(
            operation,
            "unexpected success without an output buffer",
        )),
    }
}

fn returned_text<'a>(
    buffer: &'a [u16],
    units: usize,
    operation: &'static str,
) -> Result<&'a [u16], TraceError> {
    buffer
        .get(..units)
        .ok_or_else(|| invalid(operation, "invalid native text length"))
}
