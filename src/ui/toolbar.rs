//! Search, filters, navigation and state of the current query.

use std::time::Instant;

use eframe::egui::{self, Button, Frame, Key, RichText, TextEdit, Ui};
use wintrace::domain::{ErrorKind, EventFilter, EventTime};

use super::{PageState, WinTrace, text, theme};

/// Filter fields as typed, before validation.
#[derive(Clone, Default, PartialEq)]
pub(super) struct FilterInputs {
    pub(super) search: String,
    pub(super) event_id: String,
    pub(super) level: Option<u8>,
    pub(super) provider: String,
    pub(super) computer: String,
    pub(super) from: String,
    pub(super) until: String,
}

impl FilterInputs {
    pub(super) fn parse(&self) -> Result<EventFilter, &'static str> {
        let text = |input: &str| Some(input.trim().to_owned()).filter(|input| !input.is_empty());
        let time = |input: &str| {
            text(input)
                .map(|input| EventTime::parse_span(&input).ok_or(text::INVALID_TIME))
                .transpose()
        };
        Ok(EventFilter {
            event_id: text(&self.event_id)
                .map(|id| id.parse().map_err(|_| text::INVALID_ID))
                .transpose()?,
            level: self.level,
            provider: text(&self.provider),
            computer: text(&self.computer),
            from: time(&self.from)?.map(|(start, _)| start),
            until: time(&self.until)?.map(|(_, end)| end),
            text: text(&self.search),
        })
    }

    /// Number of structured filters in use, which the collapsed row does not show.
    fn active(&self) -> usize {
        let texts = [
            &self.event_id,
            &self.provider,
            &self.computer,
            &self.from,
            &self.until,
        ];
        texts.iter().filter(|text| !text.trim().is_empty()).count()
            + usize::from(self.level.is_some())
    }
}

impl WinTrace {
    pub(super) fn title_bar(&mut self, ctx: &egui::Context) {
        let frame = Frame::new()
            .fill(theme::PANEL)
            .inner_margin(egui::Margin::symmetric(12, 7));
        egui::TopBottomPanel::top("title")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("WinTrace")
                            .size(19.0)
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ui.add_space(10.0);
                    let search = ui
                        .add(
                            TextEdit::singleline(&mut self.inputs.search)
                                .hint_text(theme::hint(text::SEARCH_HINT))
                                .desired_width((ui.available_width() - 390.0).clamp(160.0, 520.0)),
                        )
                        .on_hover_text(text::SEARCH_HELP);
                    search.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::TextEdit,
                            true,
                            text::SEARCH_HINT,
                        )
                    });
                    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::F)) {
                        search.request_focus();
                    }
                    if search.changed() {
                        self.search_edited = Some(Instant::now());
                    }
                    if submitted(ui, &search) {
                        self.apply_filters();
                    }
                    let active = self.inputs.active();
                    ui.toggle_value(&mut self.filters_open, text::filters(active));
                    if ui
                        .toggle_value(&mut self.grouped, text::GROUP)
                        .on_hover_text(text::GROUP_HINT)
                        .changed()
                    {
                        self.update_summary();
                    }
                    let mut live = self.live.is_some();
                    let ready = self.catalog.complete;
                    if ui
                        .add_enabled_ui(ready, |ui| ui.toggle_value(&mut live, text::LIVE))
                        .inner
                        .on_hover_text(text::LIVE_HINT)
                        .changed()
                    {
                        self.toggle_live();
                    }
                    ui.toggle_value(&mut self.indexes.open, text::INDEXES);
                });
            });
        if self.filters_open {
            egui::TopBottomPanel::top("filters")
                .frame(frame.fill(theme::BASE))
                .show(ctx, |ui| self.filters(ui));
        }
    }

    fn filters(&mut self, ui: &mut Ui) {
        let before = self.inputs.level;
        let mut enter = false;
        let mut field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str, width| {
            // The label and its field wrap together.
            ui.allocate_ui(egui::vec2(width + 8.0, 40.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let label = ui.label(RichText::new(label).size(11.0).color(theme::MUTED));
                    let field = ui
                        .add(
                            TextEdit::singleline(value)
                                .hint_text(theme::hint(hint))
                                .desired_width(width),
                        )
                        .labelled_by(label.id);
                    enter |= submitted(ui, &field);
                });
            });
        };
        let (mut apply, mut clear) = (false, false);
        let inputs = &mut self.inputs;
        ui.horizontal_wrapped(|ui| {
            field(ui, text::EVENT_ID, &mut inputs.event_id, text::ALL, 60.0);
            ui.allocate_ui(egui::vec2(120.0, 40.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let label =
                        ui.label(RichText::new(text::SEVERITY).size(11.0).color(theme::MUTED));
                    egui::ComboBox::from_id_salt("severity")
                        .width(112.0)
                        .selected_text(text::filter_level(inputs.level))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut inputs.level, None, text::filter_level(None));
                            for (level, label) in text::LEVELS {
                                ui.selectable_value(&mut inputs.level, Some(level), label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                });
            });
            let name = text::EXACT_NAME;
            field(ui, text::PROVIDER, &mut inputs.provider, name, 210.0);
            field(ui, text::COMPUTER, &mut inputs.computer, name, 120.0);
            field(ui, text::FROM, &mut inputs.from, text::TIME_HINT, 135.0);
            field(ui, text::UNTIL, &mut inputs.until, text::TIME_HINT, 135.0);
            ui.vertical(|ui| {
                ui.add_space(15.0);
                ui.horizontal(|ui| {
                    apply = ui.button(text::APPLY).clicked();
                    clear = ui.button(text::CLEAR).clicked();
                });
            });
        });
        if let Some(message) = self.invalid_input {
            ui.colored_label(theme::ERROR, message);
        }
        if clear {
            self.inputs = FilterInputs {
                search: std::mem::take(&mut self.inputs.search),
                ..Default::default()
            };
        }
        if apply || clear || enter || before != self.inputs.level {
            self.apply_filters();
        }
    }

    /// Title of the query, navigation and progress in one line.
    pub(super) fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if !self.views.is_empty()
                && ui
                    .button(text::BACK)
                    .on_hover_text(text::BACK_HINT)
                    .clicked()
            {
                self.go_back();
            }
            let title = self.scope_title();
            ui.add(egui::Label::new(RichText::new(&*title).size(18.0).strong()).truncate())
                .on_hover_text(self.scope_names());
            self.progress(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(text::REFRESH).on_hover_text("F5").clicked() {
                    self.refresh();
                }
                if self.live.is_some() {
                    self.live_controls(ui);
                } else if !self.grouped {
                    self.navigation(ui);
                }
            });
        });
        ui.add_space(4.0);
        self.index_notice(ui);
    }

    fn progress(&mut self, ui: &mut Ui) {
        match self.page_state {
            PageState::Loading => {
                ui.spinner();
                if ui.button(text::CANCEL).clicked() {
                    self.stop_reading();
                    self.live = None;
                    self.page_state = PageState::Cancelled;
                }
            }
            PageState::Cancelled => {
                ui.colored_label(theme::WARNING, text::CANCELLED);
            }
            PageState::Failed(error) if error.kind != ErrorKind::NotIndexed => {
                ui.colored_label(theme::ERROR, text::error(error));
            }
            PageState::Ready | PageState::Failed(_) => {}
        }
        // The notice about indexes already covers the channels without one.
        let unreadable = || {
            self.failures
                .iter()
                .filter(|(_, error)| error.kind != ErrorKind::NotIndexed)
        };
        let count = unreadable().count();
        if count > 0 {
            ui.colored_label(theme::WARNING, text::unreadable(count))
                .on_hover_ui(|ui| {
                    for (channel, error) in unreadable().take(12) {
                        ui.label(format!("{channel}: {}", text::error(*error)));
                    }
                });
        }
    }

    fn navigation(&mut self, ui: &mut Ui) {
        // Laid out from right to left.
        let older = self.older.clone();
        if ui
            .add_enabled(older.is_some(), Button::new(text::OLDER))
            .clicked()
            && let Some(position) = older
        {
            self.go_older(&position);
        }
        if ui
            .add_enabled(!self.previous.is_empty(), Button::new(text::RECENT))
            .clicked()
        {
            self.go_newer();
        }
        let page = self.previous.len() + 1;
        ui.colored_label(theme::MUTED, text::page(page, self.rows.len()));
    }
}

fn submitted(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}
