//! CSV and JSON files with the events of a query or a selection.

use std::{
    fs,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    domain::{Cancellation, ErrorKind, EventSummary, TraceError},
    eventlog::{self, EventText},
};

/// Events whose messages are held in memory at once.
pub(crate) const EXPORT_BATCH: usize = 4096;

/// Format of an exported file. Field names do not depend on the interface language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportFormat {
    /// UTF-8 with BOM, commas and a header row.
    Csv,
    /// An array with one object per event.
    Json,
}

impl ExportFormat {
    /// Extension of the files, without a dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

const FIELDS: [&str; 10] = [
    "time_utc",
    "level",
    "level_name",
    "event_id",
    "provider",
    "channel",
    "record_id",
    "computer",
    "source_file",
    "message",
];

enum Value {
    Null,
    Number(u64),
    Text(String),
}

fn values(event: &EventSummary, text: Option<&EventText>) -> [Value; 10] {
    let string = |value: &str| Value::Text(value.to_owned());
    let level_name = event.level.and_then(|level| {
        [
            "LogAlways",
            "Critical",
            "Error",
            "Warning",
            "Information",
            "Verbose",
        ]
        .get(usize::from(level))
    });
    let file = eventlog::is_file(&event.channel)
        .then(|| event.channel.rsplit('\\').next().unwrap_or_default());
    [
        event.time.map_or(Value::Null, |time| {
            let fraction = time.filetime() % 10_000_000;
            Value::Text(format!(
                "{}.{fraction:07}Z",
                time.to_string().replace(' ', "T")
            ))
        }),
        event
            .level
            .map_or(Value::Null, |level| Value::Number(level.into())),
        level_name.map_or(Value::Null, |name| string(name)),
        Value::Number(event.event_id.into()),
        string(&event.provider),
        match (text, file) {
            (Some(text), _) => string(&text.channel),
            (None, None) => string(&event.channel),
            (None, Some(_)) => Value::Null,
        },
        Value::Number(event.record_id),
        string(&event.computer),
        file.map_or(Value::Null, string),
        // An event can disappear from the log before its message is read.
        text.map_or(Value::Null, |text| string(&text.text)),
    ]
}

/// A file that only takes its final name once it is complete.
pub(crate) struct Exporter {
    output: Option<BufWriter<fs::File>>,
    partial: PathBuf,
    path: PathBuf,
    format: ExportFormat,
    written: u64,
}

fn failed(error: io::Error) -> TraceError {
    TraceError {
        kind: ErrorKind::Export,
        operation: "export",
        hresult: error
            .raw_os_error()
            .map(|code| windows::core::HRESULT::from_win32(code as u32).0),
        context: "unable to write the exported file",
    }
}

impl Exporter {
    pub(crate) fn create(path: &Path, format: ExportFormat) -> Result<Self, TraceError> {
        let mut partial = path.as_os_str().to_owned();
        partial.push(format!(".{}.partial", std::process::id()));
        let partial = PathBuf::from(partial);
        let file = fs::File::create_new(&partial).map_err(failed)?;
        let mut exporter = Self {
            output: Some(BufWriter::new(file)),
            partial,
            path: path.to_owned(),
            format,
            written: 0,
        };
        let header = match format {
            // Excel only recognizes UTF-8 with this mark.
            ExportFormat::Csv => format!("\u{feff}{}\r\n", FIELDS.join(",")),
            ExportFormat::Json => "[".into(),
        };
        exporter.write(&header)?;
        Ok(exporter)
    }

    fn write(&mut self, text: &str) -> Result<(), TraceError> {
        match &mut self.output {
            Some(output) => output.write_all(text.as_bytes()).map_err(failed),
            None => Ok(()),
        }
    }

    /// Resolves the messages of some events and writes them in the given order.
    pub(crate) fn events(
        &mut self,
        events: &[EventSummary],
        cancel: &Cancellation,
    ) -> Result<u64, TraceError> {
        let mut channels: Vec<(&Arc<str>, Vec<usize>)> = Vec::new();
        for (index, event) in events.iter().enumerate() {
            match channels
                .iter_mut()
                .find(|(name, _)| **name == event.channel)
            {
                Some((_, indexes)) => indexes.push(index),
                None => channels.push((&event.channel, vec![index])),
            }
        }
        let mut texts: Vec<Option<EventText>> = Vec::new();
        texts.resize_with(events.len(), || None);
        for (_, indexes) in channels {
            let selected: Vec<_> = indexes.iter().map(|index| &events[*index]).collect();
            eventlog::read_texts(&selected, cancel, |position, text| {
                texts[indexes[position]] = Some(text);
            })?;
        }
        for (event, text) in events.iter().zip(&texts) {
            let line = match self.format {
                ExportFormat::Csv => csv_line(&values(event, text.as_ref())),
                ExportFormat::Json => {
                    let separator = if self.written > 0 { "," } else { "" };
                    format!(
                        "{separator}\n{}",
                        json_object(&values(event, text.as_ref()))
                    )
                }
            };
            self.write(&line)?;
            self.written += 1;
        }
        Ok(self.written)
    }

    /// Completes the file and replaces any previous one with the same name.
    pub(crate) fn finish(mut self) -> Result<u64, TraceError> {
        if self.format == ExportFormat::Json {
            self.write("\n]\n")?;
        }
        if let Some(output) = self.output.take() {
            let file = output
                .into_inner()
                .map_err(|error| failed(error.into_error()))?;
            file.sync_all().map_err(failed)?;
            drop(file);
            fs::rename(&self.partial, &self.path).map_err(failed)?;
        }
        Ok(self.written)
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        // After a success the file already has another name.
        drop(self.output.take());
        let _ = fs::remove_file(&self.partial);
    }
}

fn csv_line(values: &[Value]) -> String {
    let mut line = String::new();
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        match value {
            Value::Null => {}
            Value::Number(number) => line.push_str(&number.to_string()),
            Value::Text(text) => {
                // Any program can write events, and a spreadsheet would run these as formulas.
                let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
                let quote = if formula { "'" } else { "" };
                line.push_str(&format!("\"{quote}{}\"", text.replace('"', "\"\"")));
            }
        }
    }
    line + "\r\n"
}

fn json_object(values: &[Value]) -> String {
    let mut object = String::from("{");
    for (index, (name, value)) in FIELDS.iter().zip(values).enumerate() {
        if index > 0 {
            object.push(',');
        }
        object.push_str(&format!("\"{name}\":"));
        match value {
            Value::Null => object.push_str("null"),
            Value::Number(number) => object.push_str(&number.to_string()),
            Value::Text(text) => {
                object.push('"');
                for character in text.chars() {
                    match character {
                        '"' => object.push_str("\\\""),
                        '\\' => object.push_str("\\\\"),
                        '\n' => object.push_str("\\n"),
                        '\r' => object.push_str("\\r"),
                        '\t' => object.push_str("\\t"),
                        control if control < ' ' => {
                            object.push_str(&format!("\\u{:04x}", u32::from(control)));
                        }
                        other => object.push(other),
                    }
                }
                object.push('"');
            }
        }
    }
    object + "}"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::EventTime;

    fn event(channel: &str) -> EventSummary {
        EventSummary {
            channel: channel.into(),
            record_id: 7,
            event_id: 1000,
            provider: "=cmd()".into(),
            level: Some(2),
            task: 0,
            time: EventTime::from_filetime(133_801_632_000_000_001),
            computer: "PC".into(),
        }
    }

    #[test]
    fn hostile_text_stays_inside_its_field() {
        let text = EventText {
            channel: "Application".into(),
            text: "a \"b\",\r\n\u{1}\\ñ".into(),
        };
        let fields = values(&event("C:\\logs\\a.evtx"), Some(&text));
        assert_eq!(
            csv_line(&fields),
            "\"2025-01-01T00:00:00.0000001Z\",2,\"Error\",1000,\"'=cmd()\",\"Application\",7,\"PC\",\"a.evtx\",\"a \"\"b\"\",\r\n\u{1}\\ñ\"\r\n"
        );
        assert_eq!(
            json_object(&fields),
            "{\"time_utc\":\"2025-01-01T00:00:00.0000001Z\",\"level\":2,\"level_name\":\"Error\",\"event_id\":1000,\"provider\":\"=cmd()\",\"channel\":\"Application\",\"record_id\":7,\"computer\":\"PC\",\"source_file\":\"a.evtx\",\"message\":\"a \\\"b\\\",\\r\\n\\u0001\\\\ñ\"}"
        );
        assert!(json_object(&values(&event("System"), None)).ends_with(
            "\"channel\":\"System\",\"record_id\":7,\"computer\":\"PC\",\"source_file\":null,\"message\":null}"
        ));
    }

    #[test]
    fn an_unfinished_export_leaves_the_previous_file() {
        let path = std::env::temp_dir().join(format!("rustyevents-export-{}", std::process::id()));
        fs::write(&path, "previous").unwrap();
        let exporter = Exporter::create(&path, ExportFormat::Json).unwrap();
        let partial = exporter.partial.clone();
        assert!(partial.exists());
        drop(exporter);
        assert!(!partial.exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), "previous");
        let exporter = Exporter::create(&path, ExportFormat::Json).unwrap();
        assert_eq!(exporter.finish().unwrap(), 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), "[\n]\n");
        fs::remove_file(&path).unwrap();
    }
}
