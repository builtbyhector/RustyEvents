//! Message and XML of the selected event.

use eframe::egui::{self, Label, RichText, ScrollArea, Ui};

use super::{NEARBY_MINUTES, WinTrace, text, theme};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DetailTab {
    Message,
    Xml,
}

impl WinTrace {
    pub(super) fn details(&mut self, ui: &mut Ui) {
        let Some(selected) = &self.selected else {
            ui.colored_label(theme::MUTED, text::SELECT_EVENT);
            return;
        };
        let mut nearby = None;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, DetailTab::Message, text::MESSAGE);
            ui.selectable_value(&mut self.tab, DetailTab::Xml, text::XML);
            let body = self.detail.as_ref().and_then(|detail| {
                let detail = detail.as_ref().ok()?;
                match self.tab {
                    DetailTab::Message => detail.message.as_ref().ok(),
                    DetailTab::Xml => detail.xml.as_ref().ok(),
                }
            });
            if ui
                .add_enabled(body.is_some(), egui::Button::new(text::COPY))
                .clicked()
                && let Some(body) = body
            {
                ui.ctx().copy_text(body.clone());
            }
            ui.separator();
            ui.label(text::NEARBY).on_hover_text(text::NEARBY_HINT);
            for minutes in NEARBY_MINUTES {
                let enabled = selected.time.is_some() && self.catalog.complete;
                if ui
                    .add_enabled(enabled, egui::Button::new(text::plus_minus(minutes)))
                    .on_hover_text(text::NEARBY_HINT)
                    .clicked()
                {
                    nearby = Some((selected.clone(), minutes));
                }
            }
            ui.separator();
            ui.colored_label(theme::MUTED, text::selected_event(selected));
        });
        ui.add_space(4.0);
        match &self.detail {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text::LOADING);
                });
            }
            Some(Err(error)) => {
                ui.colored_label(theme::ERROR, text::error(*error));
            }
            Some(Ok(detail)) => {
                let (body, explanation) = match self.tab {
                    DetailTab::Message => (&detail.message, text::MESSAGE_UNAVAILABLE),
                    DetailTab::Xml => (&detail.xml, text::XML_UNAVAILABLE),
                };
                match body {
                    Ok(body) => {
                        ScrollArea::vertical()
                            .id_salt((
                                "detail",
                                &selected.channel,
                                selected.record_id,
                                self.tab == DetailTab::Xml,
                            ))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let content = match self.tab {
                                    DetailTab::Message => RichText::new(body),
                                    DetailTab::Xml => RichText::new(body).monospace(),
                                };
                                ui.add(Label::new(content).wrap().selectable(true));
                            });
                    }
                    Err(error) => {
                        ui.colored_label(theme::WARNING, explanation);
                        ui.colored_label(theme::MUTED, text::error(*error));
                    }
                }
            }
        }
        if let Some((event, minutes)) = nearby {
            self.show_nearby(event, minutes);
        }
    }
}
