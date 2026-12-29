//! Menu to write events to a file, and its progress.

use eframe::egui::{self, Button, RichText, Ui};
use wintrace::{
    domain::{EventSummary, TraceError},
    export::ExportFormat,
    platform::Dialog,
    service::{ExportSource, ExportUpdate, Request},
};

use super::{WinTrace, poll_once, text, theme};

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

impl WinTrace {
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

    pub(super) fn export_menu(&mut self, ui: &mut Ui) {
        let running = self.export.job.is_some();
        ui.add_enabled_ui(!running, |ui| {
            ui.menu_button(text::export(), |ui| {
                let formats = [
                    (ExportFormat::Csv, "CSV", text::export_all_csv()),
                    (ExportFormat::Json, "JSON", text::export_all_json()),
                ];
                for (format, _, label) in formats {
                    if ui.button(label).clicked() {
                        self.start_export(ExportSource::Query(self.request.clone()), format);
                    }
                }
                ui.separator();
                let chosen = match self.marked.len() {
                    0 => usize::from(self.selected.is_some()),
                    marked => marked,
                };
                for (format, name, _) in formats {
                    let button = Button::new(text::export_selection(chosen, name));
                    if ui.add_enabled(chosen > 0, button).clicked() {
                        self.start_export(ExportSource::Events(self.chosen_events()), format);
                    }
                }
                ui.label(
                    RichText::new(text::export_selection_hint())
                        .size(11.0)
                        .color(theme::MUTED),
                );
            });
        });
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
                    theme::WARNING
                } else {
                    theme::ACCENT
                };
                (text::exported(*events, *failures), color, false)
            }
            (Some(Err(error)), _) => (text::error(*error), theme::ERROR, false),
            (None, Some(events)) => (text::exporting(events), theme::INK, true),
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
