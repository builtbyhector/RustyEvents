//! Properties, message, data and XML of the selected event.

use eframe::egui::{self, Label, RichText, ScrollArea, Ui};
use rustyevents::domain::EventSummary;

use super::{NEARBY_MINUTES, RustyEvents, is_channel, text, theme};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DetailTab {
    General,
    Details,
    Xml,
}

/// One value of the event XML, below the element that contains it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Field {
    depth: usize,
    name: String,
    value: String,
}

impl RustyEvents {
    /// Labels and values of the General tab.
    fn properties(&self, event: &EventSummary) -> Vec<(&'static str, String)> {
        let time = event.time.map_or_else(
            || text::MISSING.into(),
            |time| self.clock.show(time).zoned.clone(),
        );
        vec![
            (text::channel(), text::log_name(&event.channel).into()),
            (text::provider(), event.provider.to_string()),
            (text::event_id(), event.event_id.to_string()),
            (text::severity(), text::level(event.level)),
            (text::event_time(), time),
            (text::task(), self.task_name(event).into_owned()),
            (text::computer(), event.computer.to_string()),
            (text::record(), event.record_id.to_string()),
        ]
    }

    /// Content of the visible tab as plain text.
    pub(super) fn detail_text(&self) -> Option<String> {
        let event = self.selected.as_ref()?;
        let detail = self.detail.as_ref()?.as_ref().ok()?;
        match self.tab {
            DetailTab::General => {
                let mut content = String::new();
                for (label, value) in self.properties(event) {
                    content.push_str(&format!("{label}: {value}\n"));
                }
                if let Ok(message) = &detail.message {
                    content.push_str(&format!("\n{message}\n"));
                }
                Some(content)
            }
            DetailTab::Details if self.fields.is_empty() => None,
            DetailTab::Details => Some(
                self.fields
                    .iter()
                    .map(|field| {
                        let indent = "  ".repeat(field.depth);
                        format!("{indent}{}: {}\n", field.name, field.value)
                    })
                    .collect(),
            ),
            DetailTab::Xml => detail.xml.as_ref().ok().cloned(),
        }
    }

    pub(super) fn details(&mut self, ui: &mut Ui) {
        // The panel takes the size of its content, which is small while an event loads.
        ui.set_min_height(ui.available_height());
        let Some(selected) = self.selected.clone() else {
            ui.centered_and_justified(|ui| ui.colored_label(theme::muted(), text::select_event()));
            return;
        };
        let mut nearby = None;
        ui.horizontal(|ui| {
            for (tab, label) in [
                (DetailTab::General, text::general()),
                (DetailTab::Details, text::details()),
                (DetailTab::Xml, text::XML),
            ] {
                ui.selectable_value(&mut self.tab, tab, label);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let content = matches!(self.detail, Some(Ok(_)));
                if ui
                    .add_enabled(content, egui::Button::new(text::copy()))
                    .on_hover_text("Ctrl+C")
                    .clicked()
                    && let Some(content) = self.detail_text()
                {
                    ui.ctx().copy_text(content);
                }
                ui.menu_button(text::nearby_events(), |ui| {
                    nearby = self.nearby_menu(ui, Some(&selected));
                })
                .response
                .on_hover_text(text::nearby_hint());
            });
        });
        ui.separator();
        match &self.detail {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text::loading());
                });
            }
            Some(Err(error)) => {
                ui.colored_label(theme::error(), text::error(*error));
            }
            Some(Ok(detail)) => {
                let salt = (&selected.channel, selected.record_id, self.tab as u8);
                let area = ScrollArea::vertical()
                    .id_salt(("detail", salt))
                    .auto_shrink([false, false]);
                match (self.tab, &detail.message, &detail.xml) {
                    (DetailTab::General, message, _) => {
                        let show_message = |ui: &mut Ui| match message {
                            Ok(message) => {
                                ui.add(Label::new(message).wrap().selectable(true));
                            }
                            Err(error) => {
                                ui.colored_label(theme::warning(), text::message_unavailable());
                                ui.colored_label(theme::muted(), text::error(*error));
                            }
                        };
                        let properties = self.properties(&selected);
                        if ui.available_width() < 720.0 {
                            area.show(ui, |ui| {
                                show_message(ui);
                                ui.separator();
                                pairs(ui, &properties);
                            });
                        } else {
                            let width = (ui.available_width() * 0.4).min(440.0);
                            egui::SidePanel::right("properties")
                                .exact_width(width)
                                .resizable(false)
                                .frame(egui::Frame::new().inner_margin(egui::Margin {
                                    left: 10,
                                    ..Default::default()
                                }))
                                .show_inside(ui, |ui| {
                                    ScrollArea::vertical()
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| pairs(ui, &properties));
                                });
                            area.show(ui, show_message);
                        }
                    }
                    (_, _, Err(error)) => {
                        ui.colored_label(theme::warning(), text::xml_unavailable());
                        ui.colored_label(theme::muted(), text::error(*error));
                    }
                    (DetailTab::Details, ..) => {
                        area.show(ui, |ui| {
                            for field in &self.fields {
                                pair(ui, field.depth, &field.name, &field.value);
                            }
                        });
                    }
                    (DetailTab::Xml, _, Ok(xml)) => {
                        area.show(ui, |ui| {
                            let xml = RichText::new(xml).monospace();
                            ui.add(Label::new(xml).wrap().selectable(true));
                        });
                    }
                }
            }
        }
        if let Some(minutes) = nearby {
            self.show_nearby(selected, minutes);
        }
    }

    /// Intervals around an event. Returns the one that the user chooses.
    pub(super) fn nearby_menu(&self, ui: &mut Ui, event: Option<&EventSummary>) -> Option<u64> {
        let enabled = event.is_some_and(|event| {
            // The search covers every log, which has to be known first.
            event.time.is_some() && (self.catalog.complete || !is_channel(&event.channel))
        });
        let mut chosen = None;
        for minutes in NEARBY_MINUTES {
            let button = egui::Button::new(text::nearby(minutes));
            if ui
                .add_enabled(enabled, button)
                .on_hover_text(text::nearby_hint())
                .on_disabled_hover_text(text::select_first())
                .clicked()
            {
                chosen = Some(minutes);
                ui.close();
            }
        }
        chosen
    }
}

fn pairs(ui: &mut Ui, properties: &[(&str, String)]) {
    for (label, value) in properties {
        pair(ui, 0, label, value);
    }
}

/// A name and a value that can take several lines.
fn pair(ui: &mut Ui, depth: usize, name: &str, value: &str) {
    let column = (ui.available_width() * 0.4).min(230.0);
    ui.horizontal_top(|ui| {
        let indent = depth as f32 * 14.0;
        ui.add_space(indent);
        let width = (column - indent).max(60.0);
        ui.allocate_ui(egui::vec2(width, 18.0), |ui| {
            ui.set_width(width);
            let color = if value.is_empty() {
                theme::ink()
            } else {
                theme::muted()
            };
            ui.add(Label::new(RichText::new(name).color(color)).wrap());
        });
        ui.add(Label::new(value).wrap().selectable(true));
    });
}

/// Lists the elements and attributes of the XML that Windows generates for an event.
///
/// It is always well formed. Anything unexpected is skipped instead of guessed,
/// and the XML tab still shows it.
pub(super) fn fields(xml: &str) -> Vec<Field> {
    let mut fields: Vec<Field> = Vec::new();
    let mut depth: usize = 0;
    for piece in xml.split('<').skip(1) {
        let (tag, content) = piece.split_once('>').unwrap_or((piece, ""));
        if tag.starts_with('/') {
            depth = depth.saturating_sub(1);
            continue;
        }
        if tag.starts_with(['?', '!']) {
            continue;
        }
        let closed = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (element, mut rest) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let mut attributes = Vec::new();
        while let Some((name, quoted)) = rest.split_once('=') {
            let quoted = quoted.trim_start();
            let Some(quote) = quoted.chars().next().filter(|it| matches!(it, '"' | '\'')) else {
                break;
            };
            let Some((value, after)) = quoted[1..].split_once(quote) else {
                break;
            };
            attributes.push((name.trim(), unescape(value)));
            rest = after;
        }
        // The root only wraps the sections.
        if depth > 0 {
            let mut name = element.to_owned();
            // `<Data Name='x'>` is known by the name that its provider gives it.
            if element == "Data"
                && let Some(index) = attributes.iter().position(|(name, _)| *name == "Name")
            {
                name = attributes.remove(index).1;
            }
            fields.push(Field {
                depth: depth - 1,
                name,
                value: unescape(content.trim()),
            });
            for (name, value) in attributes {
                if !name.starts_with("xmlns") {
                    fields.push(Field {
                        depth,
                        name: name.into(),
                        value,
                    });
                }
            }
        }
        if !closed {
            depth += 1;
        }
    }
    fields
}

fn unescape(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        output.push_str(before);
        let decoded = after.split_once(';').and_then(|(entity, after)| {
            let character = match entity {
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "amp" => '&',
                _ => {
                    let number = entity.strip_prefix('#')?;
                    let code = match number.strip_prefix('x') {
                        Some(digits) => u32::from_str_radix(digits, 16),
                        None => number.parse(),
                    };
                    char::from_u32(code.ok()?)?
                }
            };
            Some((character, after))
        });
        match decoded {
            Some((character, after)) => {
                output.push(character);
                rest = after;
            }
            None => {
                output.push('&');
                rest = after;
            }
        }
    }
    output + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_xml_becomes_named_values() {
        let xml = "<Event xmlns='http://x'><System><Provider Name='A &amp; B' Guid=\"{1}\"/>\
                   <EventID>41</EventID><Security/></System><EventData>\
                   <Data Name='Path'>C:\\a &lt;b&gt;&#xE1;&bad;</Data><Data>plain</Data>\
                   </EventData></Event>";
        let expected = [
            (0, "System", ""),
            (1, "Provider", ""),
            (2, "Name", "A & B"),
            (2, "Guid", "{1}"),
            (1, "EventID", "41"),
            (1, "Security", ""),
            (0, "EventData", ""),
            (1, "Path", "C:\\a <b>á&bad;"),
            (1, "Data", "plain"),
        ];
        let found = fields(xml);
        let found: Vec<_> = found
            .iter()
            .map(|field| (field.depth, field.name.as_str(), field.value.as_str()))
            .collect();
        assert_eq!(found, expected);
        for damaged in [
            "",
            "<",
            "</a></b>",
            "<a b=>",
            "<a b='c",
            "<é ü='&#x110000;'/>",
        ] {
            fields(damaged);
        }
    }
}
