//! Message and XML of the selected event.

use eframe::egui::{self, Label, RichText, ScrollArea, Ui};

use super::{NEARBY_MINUTES, WinTrace, is_channel, text, theme};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DetailTab {
    Message,
    Xml,
}

impl WinTrace {
    pub(super) fn details(&mut self, ui: &mut Ui) {
        let Some(selected) = &self.selected else {
            ui.colored_label(theme::MUTED, text::select_event());
            return;
        };
        let mut nearby = None;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tab, DetailTab::Message, text::message());
            ui.selectable_value(&mut self.tab, DetailTab::Xml, text::XML);
            let body = self.detail.as_ref().and_then(|detail| {
                let detail = detail.as_ref().ok()?;
                match self.tab {
                    DetailTab::Message => detail.message.as_ref().ok(),
                    DetailTab::Xml => detail.xml.as_ref().ok(),
                }
            });
            if ui
                .add_enabled(body.is_some(), egui::Button::new(text::copy()))
                .clicked()
                && let Some(body) = body
            {
                ui.ctx().copy_text(body.clone());
            }
            ui.separator();
            ui.label(text::nearby_events())
                .on_hover_text(text::nearby_hint());
            for minutes in NEARBY_MINUTES {
                let ready = self.catalog.complete || !is_channel(&selected.channel);
                let enabled = selected.time.is_some() && ready;
                if ui
                    .add_enabled(enabled, egui::Button::new(text::plus_minus(minutes)))
                    .on_hover_text(text::nearby_hint())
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
                    ui.label(text::loading());
                });
            }
            Some(Err(error)) => {
                ui.colored_label(theme::ERROR, text::error(*error));
            }
            Some(Ok(detail)) => {
                let (body, explanation) = match self.tab {
                    DetailTab::Message => (&detail.message, text::message_unavailable()),
                    DetailTab::Xml => (&detail.xml, text::xml_unavailable()),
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
