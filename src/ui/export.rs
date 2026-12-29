//! Menu to write events to a file, and its progress.

use eframe::egui::{self, Button, RichText, Ui};
use rustyevents::{
    domain::{EventSummary, TraceError},
    export::ExportFormat,
    platform::Dialog,
    service::{ExportSource, ExportUpdate, Request},
};

use super::{RustyEvents, poll_once, shortcuts, text, theme};

/// The current export, or the outcome of the last one.
#[derive(Default)]
pub(super) struct Export {
    job: Option<Request<ExportUpdate>>,
    /// Events written, once a destination has been chosen.
    written: Option<u64>,
    outcome: Option<Result<(u64, usize), TraceError>>,
}

impl Export {
    pub(super) fn is_running(&self) -> bool {
        self.job.is_some()
    }
}

impl RustyEvents {
    /// Events marked in the table, or the one whose details are visible.
    fn chosen_events(&self) -> Vec<EventSummary> {
        if self.marked.is_empty() {
            return self.selected.iter().cloned().collect();
        }
        self.rows
            .iter()
            .filter(|event| self.is_marked(event))
            .cloned()
            .collect()
    }

    /// Events that an export of the selection would write.
    pub(super) fn chosen_count(&self) -> usize {
        match self.marked.len() {
            0 => usize::from(self.selected.is_some()),
            marked => marked,
        }
    }

    pub(super) fn export_menu(&mut self, ui: &mut Ui) {
        for (format, label) in [
            (ExportFormat::Csv, text::export_all_csv()),
            (ExportFormat::Json, text::export_all_json()),
        ] {
            let mut button = Button::new(label);
            if format == ExportFormat::Csv {
                button = button.shortcut_text(ui.ctx().format_shortcut(&shortcuts::EXPORT));
            }
            if ui.add(button).clicked() {
                self.start_export(ExportSource::Query(self.request.clone()), format);
            }
        }
        ui.separator();
        if let Some(format) = self.export_selection_menu(ui) {
            self.export_selection(format);
        }
        ui.label(
            RichText::new(text::export_selection_hint())
                .size(11.0)
                .color(theme::muted()),
        );
    }

    /// Returns the format that the user chooses for the selection.
    pub(super) fn export_selection_menu(&self, ui: &mut Ui) -> Option<ExportFormat> {
        let chosen = self.chosen_count();
        let ready = chosen > 0 && !self.export.is_running();
        let mut format = None;
        for (candidate, name) in [(ExportFormat::Csv, "CSV"), (ExportFormat::Json, "JSON")] {
            let button = Button::new(text::export_selection(chosen, name));
            if ui.add_enabled(ready, button).clicked() {
                format = Some(candidate);
                ui.close();
            }
        }
        format
    }

    pub(super) fn export_selection(&mut self, format: ExportFormat) {
        self.start_export(ExportSource::Events(self.chosen_events()), format);
    }

    /// Exports every result to the format that spreadsheets open.
    pub(super) fn export_results(&mut self) {
        if !self.export.is_running() {
            self.start_export(ExportSource::Query(self.request.clone()), ExportFormat::Csv);
        }
    }

    fn start_export(&mut self, source: ExportSource, format: ExportFormat) {
        let dialog = Dialog::new(
            text::export_title(),
            match format {
                ExportFormat::Csv => text::csv_description(),
                ExportFormat::Json => text::json_description(),
            },
        );
        let name = format!("{}.{}", text::export_name(), format.extension());
        self.export = Export {
            job: Some(self.service.export(dialog, name, source, format)),
            ..Default::default()
        };
    }

    pub(super) fn poll_export(&mut self) {
        while let Some(update) = poll_once(self.export.job.as_ref()) {
            match update {
                Ok(ExportUpdate::Written(events)) => self.export.written = Some(events),
                Ok(ExportUpdate::Dismissed) => self.export = Export::default(),
                Ok(ExportUpdate::Finished { events, failures }) => {
                    self.export = Export {
                        outcome: Some(Ok((events, failures))),
                        ..Default::default()
                    };
                }
                Err(error) => {
                    self.export = Export {
                        outcome: Some(Err(error)),
                        ..Default::default()
                    };
                }
            }
        }
    }

    /// Line under the header while there is something to report.
    pub(super) fn export_notice(&mut self, ui: &mut Ui) {
        let (message, color, running) = match (&self.export.outcome, self.export.written) {
            (Some(Ok((events, failures))), _) => {
                let color = if *failures > 0 {
                    theme::warning()
                } else {
                    theme::accent()
                };
                (text::exported(*events, *failures), color, false)
            }
            (Some(Err(error)), _) => (text::error(*error), theme::error(), false),
            (None, Some(events)) => (text::exporting(events), theme::ink(), true),
            (None, None) => return,
        };
        ui.horizontal_wrapped(|ui| {
            if running {
                ui.spinner();
            }
            ui.label(RichText::new(message).color(color));
            let label = if running {
                text::cancel()
            } else {
                text::close()
            };
            if ui.add(egui::Button::new(label).small()).clicked() {
                // Dropping the request also deletes the incomplete file.
                self.export = Export::default();
            }
        });
        ui.add_space(4.0);
    }
}
