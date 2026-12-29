//! Virtualized table of events.

use std::borrow::Cow;

use eframe::egui::{self, Key, Modifiers, Rect, ScrollArea, Ui, vec2};
use rustyevents::{
    domain::{ErrorKind, EventSummary},
    service::TaskName,
};

use super::{
    MAX_TASK_PROVIDERS, PageState, RustyEvents,
    icons::{self, Icon},
    poll_once, text, theme,
};

/// Width of the icon and of the name of the level.
pub(super) const ICON: f32 = 24.0;
pub(super) const LEVEL: f32 = 106.0;

pub(super) fn level_icon(ui: &Ui, row: Rect, level: Option<u8>) {
    let area = Rect::from_min_size(row.min + vec2(3.0, 0.0), vec2(ICON, row.height()));
    icons::paint(
        ui.painter(),
        area,
        Icon::level(level),
        theme::level_color(level),
    );
}

impl RustyEvents {
    pub(super) fn table(&mut self, ui: &mut Ui) {
        self.move_selection(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let full = ui.available_width();
        // A single channel is already in the title.
        let channel = if self.request.channels().count() > 1 {
            (full * 0.24).clamp(120.0, 260.0)
        } else {
            0.0
        };
        // A narrow window leaves the record number, and then the category, to the details.
        let rest = full - channel;
        let record = if rest < 900.0 { 0.0 } else { 80.0 };
        let category = if rest < 560.0 {
            0.0
        } else {
            (rest * 0.2).clamp(130.0, 220.0)
        };
        let provider = (rest - ICON - LEVEL - 146.0 - 60.0 - category - record).max(80.0);
        let widths = [
            ICON, LEVEL, 146.0, channel, provider, 60.0, category, record,
        ];
        let titles = [
            "",
            text::severity(),
            &text::date_time(self.clock.is_local()),
            text::channel(),
            text::provider(),
            text::event_id(),
            text::task(),
            text::record_short(),
        ];
        let cells: Vec<_> = titles
            .into_iter()
            .zip(widths)
            .map(|(title, width)| (title, theme::muted(), width))
            .collect();
        theme::header(ui, &cells);
        if self.rows.is_empty() {
            self.empty_table(ui);
        }

        let mut chosen = None;
        let mut narrowed = None;
        let mut nearby = None;
        let mut export = None;
        let mut unnamed = Vec::new();
        let mut area = ScrollArea::vertical()
            .id_salt(("events", self.scroll_revision))
            .auto_shrink([false, false]);
        if let Some(offset) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(offset);
        }
        let output = area.show_rows(ui, theme::ROW_HEIGHT, self.rows.len(), |ui, range| {
            for index in range {
                let event = &self.rows[index];
                let active = if self.marked.is_empty() {
                    self.selected.as_ref() == Some(event)
                } else {
                    self.is_marked(event)
                };
                let shown = event.time.map(|time| self.clock.show(time));
                let time = shown.as_ref().map_or(text::MISSING, |shown| &shown.text);
                let level = text::level(event.level);
                let event_id = event.event_id.to_string();
                let record = event.record_id.to_string();
                let task = self.task_name(event).into_owned();
                if category > 0.0 && self.is_task_unknown(event) {
                    unnamed.push(event.clone());
                }
                let texts = [
                    ("", theme::ink()),
                    (level.as_str(), theme::ink()),
                    (time, theme::ink()),
                    (
                        text::log_name(text::short_name(&event.channel)),
                        theme::muted(),
                    ),
                    (
                        // The common prefix would hide the rest of the name.
                        if provider < 260.0 {
                            text::short_name(&event.provider)
                        } else {
                            &event.provider
                        },
                        theme::ink(),
                    ),
                    (&event_id, theme::ink()),
                    (&task, theme::ink()),
                    (&record, theme::muted()),
                ];
                let mut cells = [("", theme::ink(), 0.0); 8];
                for (cell, ((text, color), width)) in
                    cells.iter_mut().zip(texts.into_iter().zip(widths))
                {
                    *cell = (text, color, width);
                }
                let response = theme::row(ui, index, active, &cells);
                level_icon(ui, response.rect, event.level);
                if self.live.as_ref().is_some_and(|live| live.is_recent(event)) {
                    let mark = egui::vec2(3.0, response.rect.height());
                    let mark = egui::Rect::from_min_size(response.rect.min, mark);
                    ui.painter().rect_filled(mark, 0.0, theme::accent());
                }
                if response.clicked() {
                    chosen = Some((index, ui.input(|input| input.modifiers)));
                }
                if response.secondary_clicked() && !active {
                    chosen = Some((index, Modifiers::NONE));
                }
                response.context_menu(|ui| {
                    if ui.button(text::copy_row()).clicked() {
                        let values = [
                            &*level,
                            time,
                            &event.channel,
                            &event.provider,
                            &event_id,
                            &task,
                            &record,
                        ];
                        ui.ctx().copy_text(values.join("\t"));
                        ui.close();
                    }
                    ui.separator();
                    let mut inputs = self.inputs.clone();
                    let mut changed = false;
                    if ui.button(text::filter_id()).clicked() {
                        inputs.event_id = event_id;
                        changed = true;
                    }
                    if ui.button(text::filter_provider()).clicked() {
                        inputs.provider = event.provider.to_string();
                        changed = true;
                    }
                    if ui.button(text::filter_this_level()).clicked() {
                        inputs.level = event.level;
                        changed = true;
                    }
                    if ui.button(text::filter_computer()).clicked() {
                        inputs.computer = event.computer.to_string();
                        changed = true;
                    }
                    ui.separator();
                    nearby = self
                        .nearby_menu(ui, Some(event))
                        .map(|minutes| (event.clone(), minutes));
                    ui.separator();
                    export = self.export_selection_menu(ui);
                    if changed {
                        narrowed = Some(inputs);
                    }
                    if changed || nearby.is_some() {
                        ui.close();
                    }
                });
            }
        });
        self.request_tasks(unnamed);
        self.scroll_offset = output.state.offset.y;
        self.viewport_height = output.inner_rect.height();
        if let Some((index, modifiers)) = chosen {
            self.choose(index, modifiers);
        }
        if let Some(format) = export {
            self.export_selection(format);
        }
        if let Some(inputs) = narrowed {
            self.inputs = inputs;
            self.filters_open = true;
            self.apply_filters();
        } else if let Some((event, minutes)) = nearby {
            self.show_nearby(event, minutes);
        }
    }

    /// Name of the task category, or its number until it is known.
    pub(super) fn task_name(&self, event: &EventSummary) -> Cow<'_, str> {
        match self
            .tasks
            .get(&event.provider)
            .and_then(|names| names.get(&event.task))
        {
            Some(Some(name)) => name.into(),
            _ => text::task_number(event.task).into(),
        }
    }

    fn is_task_unknown(&self, event: &EventSummary) -> bool {
        event.task != 0
            && !self
                .tasks
                .get(&event.provider)
                .is_some_and(|names| names.contains_key(&event.task))
    }

    /// Resolves the categories of the visible rows, once for each different one.
    fn request_tasks(&mut self, mut events: Vec<EventSummary>) {
        if events.is_empty() || self.tasks_job.is_some() {
            return;
        }
        events.sort_unstable_by(|a, b| (&a.provider, a.task).cmp(&(&b.provider, b.task)));
        events.dedup_by(|a, b| a.provider == b.provider && a.task == b.task);
        self.tasks_job = Some(self.service.task_names(events));
    }

    pub(super) fn poll_tasks(&mut self) {
        let Some(result) = poll_once(self.tasks_job.as_ref()) else {
            return;
        };
        self.tasks_job = None;
        for TaskName {
            provider,
            task,
            name,
        } in result.into_iter().flatten()
        {
            if self.tasks.len() == MAX_TASK_PROVIDERS {
                self.tasks.clear();
            }
            self.tasks.entry(provider).or_default().insert(task, name);
        }
    }

    fn empty_table(&self, ui: &mut Ui) {
        let message = match self.page_state {
            PageState::Ready => text::no_events(),
            PageState::Failed(error) if error.kind == ErrorKind::NotIndexed => text::index_needed(),
            _ => return,
        };
        ui.add_space(12.0);
        ui.label(message);
        if message == text::index_needed() {
            ui.add_space(4.0);
            ui.colored_label(theme::muted(), text::index_scope());
        }
    }

    /// Moves the selection with the arrow keys while no control has the focus.
    fn move_selection(&mut self, ctx: &egui::Context) {
        if ctx.memory(|memory| memory.focused().is_some()) || self.rows.is_empty() {
            return;
        }
        let page = (self.viewport_height / theme::ROW_HEIGHT) as i64;
        let all = self.rows.len() as i64;
        let step: i64 = ctx.input_mut(|input| {
            [
                (Key::ArrowDown, 1),
                (Key::ArrowUp, -1),
                (Key::PageDown, page),
                (Key::PageUp, -page),
                (Key::End, all),
                (Key::Home, -all),
            ]
            .into_iter()
            .filter(|(key, _)| input.consume_key(Modifiers::NONE, *key))
            .map(|(_, step)| step)
            .sum()
        });
        if step == 0 {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| self.rows.iter().position(|row| row == selected));
        let index = current.map_or(0, |index| {
            (index as i64 + step).clamp(0, self.rows.len() as i64 - 1) as usize
        });
        // Shift extends the selection, as with the mouse.
        let shift = ctx.input(|input| input.modifiers.shift);
        self.choose(
            index,
            Modifiers {
                shift,
                ..Modifiers::NONE
            },
        );
        self.reveal(index);
    }

    /// Scrolls only as far as needed to show a row.
    pub(super) fn reveal(&mut self, index: usize) {
        let top = index as f32 * theme::ROW_HEIGHT;
        let lowest = top + theme::ROW_HEIGHT - self.viewport_height;
        if top < self.scroll_offset {
            self.scroll_to = Some(top);
        } else if lowest > self.scroll_offset {
            self.scroll_to = Some(lowest);
        }
    }
}
