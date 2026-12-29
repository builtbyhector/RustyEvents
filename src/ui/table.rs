//! Virtualized table of events.

use eframe::egui::{self, Key, Modifiers, ScrollArea, Ui};
use wintrace::domain::ErrorKind;

use super::{NEARBY_MINUTES, PageState, WinTrace, text, theme};

impl WinTrace {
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
        let provider = (full - 384.0 - channel).max(80.0);
        let widths = [104.0, 142.0, channel, provider, 64.0, 74.0];
        let titles = [
            text::SEVERITY,
            text::UTC,
            if channel > 0.0 { text::CHANNEL } else { "" },
            text::PROVIDER,
            text::EVENT_ID,
            text::RECORD,
        ];
        let cells: Vec<_> = titles
            .into_iter()
            .zip(widths)
            .map(|(title, width)| (title, theme::MUTED, width))
            .collect();
        theme::header(ui, &cells);
        if self.rows.is_empty() {
            self.empty_table(ui);
        }

        let mut chosen = None;
        let mut narrowed = false;
        let mut nearby = None;
        let mut area = ScrollArea::vertical()
            .id_salt(("events", self.scroll_revision))
            .auto_shrink([false, false]);
        if let Some(offset) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(offset);
        }
        let output = area.show_rows(ui, theme::ROW_HEIGHT, self.rows.len(), |ui, range| {
            for index in range {
                let event = &self.rows[index];
                let active = self.selected.as_ref() == Some(event);
                let time = event
                    .time
                    .map_or_else(|| text::MISSING.into(), |time| time.to_string());
                let level = text::level(event.level);
                let event_id = event.event_id.to_string();
                let record = event.record_id.to_string();
                let texts = [
                    (level.as_str(), theme::level_color(event.level)),
                    (&time, theme::INK),
                    (text::short_name(&event.channel), theme::MUTED),
                    (&event.provider, theme::INK),
                    (&event_id, theme::INK),
                    (&record, theme::MUTED),
                ];
                let mut cells = [("", theme::INK, 0.0); 6];
                for (cell, ((text, color), width)) in
                    cells.iter_mut().zip(texts.into_iter().zip(widths))
                {
                    *cell = (text, color, width);
                }
                let response = theme::row(ui, index, active, &cells);
                if self.live.as_ref().is_some_and(|live| live.is_recent(event)) {
                    let mark = egui::vec2(3.0, response.rect.height());
                    let mark = egui::Rect::from_min_size(response.rect.min, mark);
                    ui.painter().rect_filled(mark, 0.0, theme::ACCENT);
                }
                if response.clicked() {
                    chosen = Some(index);
                }
                response.context_menu(|ui| {
                    let inputs = &mut self.inputs;
                    if ui.button(text::FILTER_ID).clicked() {
                        inputs.event_id = event_id;
                        narrowed = true;
                    }
                    if ui.button(text::FILTER_PROVIDER).clicked() {
                        inputs.provider = event.provider.to_string();
                        narrowed = true;
                    }
                    if ui.button(text::FILTER_LEVEL).clicked() {
                        inputs.level = event.level;
                        narrowed = true;
                    }
                    if ui.button(text::FILTER_COMPUTER).clicked() {
                        inputs.computer = event.computer.to_string();
                        narrowed = true;
                    }
                    ui.separator();
                    for minutes in NEARBY_MINUTES {
                        let button = egui::Button::new(text::nearby(minutes));
                        if ui.add_enabled(event.time.is_some(), button).clicked() {
                            nearby = Some((event.clone(), minutes));
                        }
                    }
                    if narrowed || nearby.is_some() {
                        ui.close();
                    }
                });
            }
        });
        self.scroll_offset = output.state.offset.y;
        self.viewport_height = output.inner_rect.height();
        if let Some(index) = chosen {
            self.select(self.rows[index].clone());
        }
        if narrowed {
            self.filters_open = true;
            self.apply_filters();
        } else if let Some((event, minutes)) = nearby {
            self.show_nearby(event, minutes);
        }
    }

    fn empty_table(&self, ui: &mut Ui) {
        let message = match self.page_state {
            PageState::Ready => text::NO_EVENTS,
            PageState::Failed(error) if error.kind == ErrorKind::NotIndexed => text::INDEX_NEEDED,
            _ => return,
        };
        ui.add_space(12.0);
        ui.label(message);
        if message == text::INDEX_NEEDED {
            ui.add_space(4.0);
            ui.colored_label(theme::MUTED, text::INDEX_SCOPE);
        }
    }

    /// Moves the selection with the arrow keys while no control has the focus.
    fn move_selection(&mut self, ctx: &egui::Context) {
        if ctx.memory(|memory| memory.focused().is_some()) || self.rows.is_empty() {
            return;
        }
        let step = ctx.input_mut(|input| {
            i64::from(input.consume_key(Modifiers::NONE, Key::ArrowDown))
                - i64::from(input.consume_key(Modifiers::NONE, Key::ArrowUp))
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
        self.select(self.rows[index].clone());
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
