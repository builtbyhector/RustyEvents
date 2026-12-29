//! Search, filters, navigation and state of the current query.

use std::time::Instant;

use eframe::egui::{self, Button, Frame, Key, RichText, TextEdit, Ui};
use rustyevents::domain::{ErrorKind, EventFilter, EventTime};

use super::{
    PageState, RustyEvents, Scope,
    clock::Clock,
    icons::{self, Icon},
    is_channel,
    options::outlined,
    shortcuts, text, theme,
};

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
    pub(super) fn parse(&self, clock: &Clock) -> Result<EventFilter, &'static str> {
        let text = |input: &str| Some(input.trim().to_owned()).filter(|input| !input.is_empty());
        let time = |input: &str| {
            text(input)
                .map(|input| clock.parse(&input).ok_or(text::invalid_time()))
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

    /// Writes the same interval in another zone. Dates that are not valid yet stay as typed.
    pub(super) fn translate(&mut self, old: &Clock, new: &Clock) {
        const TICKS_PER_SECOND: u64 = 10_000_000;
        if let Some((start, _)) = old.parse(&self.from) {
            self.from = new.input(start);
        }
        // The field includes the whole second that it names.
        if let Some((_, end)) = old.parse(&self.until)
            && let Some(last) = EventTime::from_filetime(end.filetime() - TICKS_PER_SECOND)
        {
            self.until = new.input(last);
        }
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

impl RustyEvents {
    pub(super) fn title_bar(&mut self, ctx: &egui::Context) {
        // Below this width the buttons only show their icon.
        const LABELS: f32 = 1080.0;
        let frame = Frame::new()
            .fill(theme::panel())
            .inner_margin(egui::Margin::symmetric(8, 6));
        egui::TopBottomPanel::top("toolbar")
            .frame(frame)
            .show(ctx, |ui| {
                let compact = ui.available_width() < LABELS;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.main_actions(ui, compact);
                    let left = ui.available_width() - self.toolbar_width;
                    self.search_field(ui, left.max(120.0));
                    let start = ui.cursor().left();
                    self.advanced_actions(ui, compact);
                    // The next frame leaves exactly this room, whatever the language.
                    let width = ui.min_rect().right() - start + 2.0 * ui.spacing().item_spacing.x;
                    if (width - self.toolbar_width).abs() > 1.0 {
                        self.toolbar_width = width;
                        ctx.request_repaint();
                    }
                });
            });
        if self.filters_open {
            egui::TopBottomPanel::top("filters")
                .frame(frame.fill(theme::stripe()))
                .show(ctx, |ui| self.filters(ui));
        }
    }

    /// Everyday actions, in the order of the Windows viewer.
    fn main_actions(&mut self, ui: &mut Ui, compact: bool) {
        let ctx = ui.ctx().clone();
        let tip = |label: &str, shortcut| format!("{label} ({})", ctx.format_shortcut(&shortcut));
        ui.add_enabled_ui(!self.views.is_empty(), |ui| {
            if icons::button(ui, Icon::Back, text::back(), true, false)
                .on_hover_text(tip(text::back_hint(), shortcuts::BACK))
                .clicked()
            {
                self.go_back();
            }
        });
        if icons::button(ui, Icon::Refresh, text::refresh(), compact, false)
            .on_hover_text(tip(text::refresh(), shortcuts::REFRESH))
            .clicked()
        {
            self.refresh();
        }
        ui.add_enabled_ui(self.files_job.is_none(), |ui| {
            if icons::button(ui, Icon::Open, text::open(), compact, false)
                .on_hover_text(tip(text::open_files(), shortcuts::OPEN))
                .clicked()
            {
                self.choose_files();
            }
        });
        ui.add_enabled_ui(!self.export.is_running(), |ui| {
            let export = icons::button(ui, Icon::Export, text::export(), compact, false)
                .on_hover_text(text::export_title());
            egui::Popup::menu(&export).show(|ui| self.export_menu(ui));
        });
        ui.separator();
        let active = self.inputs.active();
        let selected = self.filters_open || active > 0;
        // The number stays visible without the label, because it changes the results.
        let filter = icons::button(
            ui,
            Icon::Filter,
            &text::filters(active),
            compact && active == 0,
            selected,
        );
        if filter
            .on_hover_text(tip(text::filter(), shortcuts::FILTER))
            .clicked()
        {
            self.filters_open = !self.filters_open;
        }
    }

    fn search_field(&mut self, ui: &mut Ui, width: f32) {
        let margin = egui::Margin {
            left: 24,
            right: 6,
            top: 4,
            bottom: 4,
        };
        let search = ui
            .add(
                TextEdit::singleline(&mut self.inputs.search)
                    .hint_text(theme::hint_text(text::search_hint()))
                    .margin(margin)
                    .desired_width(width - 30.0),
            )
            .on_hover_text(text::search_help());
        let mut icon = search.rect;
        icon.set_width(24.0);
        icons::paint(ui.painter(), icon, Icon::Search, theme::hint());
        search.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, text::search_hint())
        });
        if std::mem::take(&mut self.focus_search) {
            search.request_focus();
        }
        if search.changed() {
            self.search_edited = Some(Instant::now());
        }
        if submitted(ui, &search) {
            self.apply_filters();
        }
    }

    /// Analysis, live events and preferences, apart from the everyday actions.
    fn advanced_actions(&mut self, ui: &mut Ui, compact: bool) {
        let active = self.grouped || self.preferences.statistics;
        let analysis = icons::button(ui, Icon::Analysis, text::analysis(), compact, active)
            .on_hover_text(text::analysis());
        egui::Popup::menu(&analysis)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.analysis_menu(ui));
        ui.add_enabled_ui(self.can_go_live(), |ui| {
            if icons::button(ui, Icon::Live, text::live(), compact, self.live.is_some())
                .on_hover_text(format!(
                    "{} ({})",
                    text::live_hint(),
                    ui.ctx().format_shortcut(&shortcuts::LIVE)
                ))
                .clicked()
            {
                self.toggle_live();
            }
        });
        let options = icons::button(ui, Icon::Options, text::options(), compact, false)
            .on_hover_text(text::options());
        egui::Popup::menu(&options)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.options_menu(ui));
    }

    fn analysis_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(280.0);
        let entry = |ui: &mut Ui, on: bool, label: &str, shortcut| {
            let mut on = on;
            ui.horizontal(|ui| {
                let clicked = outlined(ui, |ui| ui.checkbox(&mut on, label)).clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(theme::hint(), ui.ctx().format_shortcut(&shortcut));
                });
                clicked
            })
        };
        let statistics = self.preferences.statistics;
        let row = entry(ui, statistics, text::statistics(), shortcuts::STATISTICS);
        row.response.on_hover_text(text::statistics_hint());
        if row.inner {
            self.toggle_statistics();
        }
        let always = &mut self.preferences.automatic_summary;
        if outlined(ui, |ui| ui.checkbox(always, text::automatic_summary()))
            .on_hover_text(text::automatic_summary_hint())
            .changed()
        {
            // Figures that nobody sees are not worth their cost.
            self.preferences.statistics |= self.preferences.automatic_summary;
            self.save_preferences();
            self.summarize();
        }
        let row = entry(ui, self.grouped, text::group(), shortcuts::GROUP);
        row.response.on_hover_text(text::group_hint());
        if row.inner {
            self.toggle_groups();
        }
        ui.separator();
        ui.colored_label(theme::muted(), text::correlation());
        if let Some(minutes) = self.nearby_menu(ui, self.selected.as_ref())
            && let Some(event) = self.selected.clone()
        {
            self.show_nearby(event, minutes);
        }
        ui.separator();
        let indexes = Button::new(format!("{}…", text::indexes()))
            .shortcut_text(ui.ctx().format_shortcut(&shortcuts::INDEXES));
        if ui.add(indexes).clicked() {
            self.indexes.open = true;
            ui.close();
        }
    }

    pub(super) fn toggle_groups(&mut self) {
        self.grouped = !self.grouped;
        self.summarize();
    }

    /// Shows the figures, calculating the ones of the current query, or hides them.
    pub(super) fn toggle_statistics(&mut self) {
        self.preferences.statistics = !self.preferences.statistics;
        self.save_preferences();
        if self.preferences.statistics {
            self.summarize();
            let ready = matches!(self.page_state, PageState::Ready);
            if ready && self.analysis.is_none() && self.analysis_job.is_none() {
                self.analyse();
            }
        }
    }

    pub(super) fn can_go_live(&self) -> bool {
        self.catalog.complete
            && (self.scope == Scope::All || self.scope_channels().iter().any(is_channel))
    }

    fn filters(&mut self, ui: &mut Ui) {
        let before = self.inputs.level;
        let mut enter = false;
        let mut field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str, width| {
            // The label and its field wrap together.
            ui.allocate_ui(egui::vec2(width + 8.0, 40.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let label = ui.label(RichText::new(label).size(11.0).color(theme::muted()));
                    let field = ui
                        .add(
                            TextEdit::singleline(value)
                                .hint_text(theme::hint_text(hint))
                                .margin(egui::Margin::symmetric(4, 4))
                                .desired_width(width),
                        )
                        .labelled_by(label.id);
                    enter |= submitted(ui, &field);
                });
            });
        };
        let (mut apply, mut clear) = (false, false);
        let inputs = &mut self.inputs;
        let local = self.clock.is_local();
        // Aligned by the top, because centering moves each field with the row.
        let layout = egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true);
        let size = egui::vec2(ui.available_width(), 0.0);
        ui.allocate_ui_with_layout(size, layout, |ui| {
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
                            .color(theme::muted()),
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
            field(
                ui,
                &text::from(local),
                &mut inputs.from,
                text::time_hint(),
                135.0,
            );
            field(
                ui,
                &text::until(local),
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
            ui.colored_label(theme::error(), message);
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
            ui.colored_label(theme::error(), text::error(error));
        }
        ui.add_space(4.0);
        self.export_notice(ui);
        self.index_notice(ui);
    }

    /// Laid out from right to left.
    fn controls(&mut self, ui: &mut Ui) {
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
        let title = self.scope_title();
        let mut heading = egui::text::LayoutJob::default();
        let format = |size, color| egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color,
            valign: egui::Align::Center,
            ..Default::default()
        };
        heading.append(&title, 0.0, format(18.0, theme::ink()));
        // The translated name goes with the one that Windows registers.
        if let Scope::Channels(channels) = &self.scope
            && let [name] = &channels[..]
            && **name != title
        {
            heading.append(name, 12.0, format(12.0, theme::hint()));
        }
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - reserve).max(40.0));
            ui.add(egui::Label::new(heading).truncate())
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
                ui.colored_label(theme::warning(), text::cancelled());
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
            ui.colored_label(theme::warning(), text::unreadable(count))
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
        let figures = text::page(page, self.rows.len(), self.total());
        ui.colored_label(theme::muted(), figures);
    }
}

fn submitted(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustyevents::platform::TimeZone;

    #[test]
    fn another_zone_writes_the_same_filter() {
        let local = Clock::with(TimeZone::named("Romance Standard Time"));
        let utc = Clock::new(true);
        let typed = FilterInputs {
            from: "2026-07-15".into(),
            until: "2026-10-25 02:30".into(),
            ..Default::default()
        };
        let filter = typed.parse(&local).unwrap();
        let mut inputs = typed.clone();
        inputs.translate(&local, &utc);
        assert_eq!(inputs.from, "2026-07-14 22:00:00");
        assert_eq!(inputs.until, "2026-10-25 01:30:59");
        assert_eq!(inputs.parse(&utc).unwrap(), filter);
        inputs.translate(&utc, &local);
        assert_eq!(inputs.parse(&local).unwrap(), filter);

        let mut unfinished = FilterInputs {
            from: "2026-1".into(),
            ..Default::default()
        };
        unfinished.translate(&local, &utc);
        assert_eq!(unfinished.from, "2026-1");
    }
}
