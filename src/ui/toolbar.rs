//! Search, filters, navigation and state of the current query.

use std::time::Instant;

use eframe::egui::{self, Button, Frame, Key, RichText, TextEdit, Ui};
use wintrace::domain::{ErrorKind, EventFilter, EventTime};

use super::{PageState, Scope, WinTrace, is_channel, text, theme};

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
                .map(|input| EventTime::parse_span(&input).ok_or(text::invalid_time()))
                .transpose()
        };
        Ok(EventFilter {
            event_id: text(&self.event_id)
                .map(|id| id.parse().map_err(|_| text::invalid_id()))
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
                                .hint_text(theme::hint(text::search_hint()))
                                .desired_width(
                                    (ui.available_width() - self.toolbar_width).clamp(120.0, 520.0),
                                ),
                        )
                        .on_hover_text(text::search_help());
                    search.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::TextEdit,
                            true,
                            text::search_hint(),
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
                    let buttons = ui.cursor().left();
                    let active = self.inputs.active();
                    ui.toggle_value(&mut self.filters_open, text::filters(active));
                    if ui
                        .toggle_value(&mut self.grouped, text::group())
                        .on_hover_text(text::group_hint())
                        .changed()
                    {
                        self.summarize();
                    }
                    let mut live = self.live.is_some();
                    let ready = self.catalog.complete
                        && (self.scope == Scope::All
                            || self.scope_channels().iter().any(is_channel));
                    if ui
                        .add_enabled_ui(ready, |ui| ui.toggle_value(&mut live, text::live()))
                        .inner
                        .on_hover_text(text::live_hint())
                        .changed()
                    {
                        self.toggle_live();
                    }
                    ui.toggle_value(&mut self.indexes.open, text::indexes());
                    self.options_menu(ui);
                    // The next frame leaves exactly this room, whatever the language.
                    let width = ui.min_rect().right() - buttons + 2.0 * ui.spacing().item_spacing.x;
                    if (width - self.toolbar_width).abs() > 1.0 {
                        self.toolbar_width = width;
                        ctx.request_repaint();
                    }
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
            field(
                ui,
                text::event_id(),
                &mut inputs.event_id,
                text::all(),
                60.0,
            );
            ui.allocate_ui(egui::vec2(120.0, 40.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let label = ui.label(
                        RichText::new(text::severity())
                            .size(11.0)
                            .color(theme::MUTED),
                    );
                    egui::ComboBox::from_id_salt("severity")
                        .width(112.0)
                        .selected_text(text::filter_level(inputs.level))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut inputs.level, None, text::filter_level(None));
                            for level in text::LEVELS {
                                let label = text::level(Some(level));
                                ui.selectable_value(&mut inputs.level, Some(level), label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                });
            });
            let name = text::exact_name();
            field(ui, text::provider(), &mut inputs.provider, name, 210.0);
            field(ui, text::computer(), &mut inputs.computer, name, 120.0);
            field(ui, text::from(), &mut inputs.from, text::time_hint(), 135.0);
            field(
                ui,
                text::until(),
                &mut inputs.until,
                text::time_hint(),
                135.0,
            );
            ui.vertical(|ui| {
                ui.add_space(15.0);
                ui.horizontal(|ui| {
                    apply = ui.button(text::apply()).clicked();
                    clear = ui.button(text::clear()).clicked();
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
        // Below this width the title and the controls need a line each.
        const ONE_LINE: f32 = 680.0;
        let narrow = ui.available_width() < ONE_LINE;
        ui.horizontal(|ui| {
            if !self.views.is_empty()
                && ui
                    .button(text::back())
                    .on_hover_text(text::back_hint())
                    .clicked()
            {
                self.go_back();
            }
            if narrow {
                self.title(ui);
                return;
            }
            // The controls take their room first, so a long title cannot push them out.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.controls(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    self.title(ui);
                });
            });
        });
        if narrow {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.controls(ui);
                });
            });
        }
        if let PageState::Failed(error) = self.page_state
            && error.kind != ErrorKind::NotIndexed
        {
            ui.colored_label(theme::ERROR, text::error(error));
        }
        ui.add_space(4.0);
        self.export_notice(ui);
        self.index_notice(ui);
    }

    /// Laid out from right to left.
    fn controls(&mut self, ui: &mut Ui) {
        if ui.button(text::refresh()).on_hover_text("F5").clicked() {
            self.refresh();
        }
        self.export_menu(ui);
        if self.live.is_some() {
            self.live_controls(ui);
        } else if !self.grouped {
            self.navigation(ui);
        }
    }

    fn title(&mut self, ui: &mut Ui) {
        // Room for the spinner and its button, or for the notice of the failures.
        let loading = matches!(self.page_state, PageState::Loading);
        let reserve = if loading || !self.failures.is_empty() {
            130.0
        } else {
            0.0
        };
        let title = RichText::new(&*self.scope_title()).size(18.0).strong();
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - reserve).max(40.0));
            ui.add(egui::Label::new(title).truncate())
                .on_hover_text(self.scope_names());
        });
        self.progress(ui);
    }

    fn progress(&mut self, ui: &mut Ui) {
        match self.page_state {
            PageState::Loading => {
                ui.spinner();
                if ui.button(text::cancel()).clicked() {
                    self.stop_reading();
                    self.live = None;
                    self.page_state = PageState::Cancelled;
                }
            }
            PageState::Cancelled => {
                ui.colored_label(theme::WARNING, text::cancelled());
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
            .add_enabled(older.is_some(), Button::new(text::older()))
            .clicked()
            && let Some(position) = older
        {
            self.go_older(&position);
        }
        if ui
            .add_enabled(!self.previous.is_empty(), Button::new(text::recent()))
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
