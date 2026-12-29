//! Figures of every match of the query: total, severity, timeline and groups.

use eframe::egui::{Align2, Button, FontId, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use rustyevents::{
    analysis::{Analysis, Bar, GroupKey, Occurrences},
    domain::{EventFilter, EventTime},
};

use super::{
    PageState, RustyEvents, Scope,
    table::{ICON, LEVEL, level_icon},
    text, theme,
};

const BARS: usize = 160;
const BARS_HEIGHT: f32 = 34.0;
const TICKS_PER_SECOND: u64 = 10_000_000;

#[derive(Clone, Copy, Default, PartialEq)]
enum GroupOrder {
    #[default]
    Count,
    Last,
}

/// Views derived from the analysis, recalculated only when it changes.
#[derive(Default)]
pub(super) struct Summary {
    bars: Vec<Bar>,
    /// Earliest and latest event.
    span: Option<(EventTime, EventTime)>,
    groups: Vec<(GroupKey, Occurrences)>,
    /// Some events belong to groups that did not fit.
    limited: bool,
    order: GroupOrder,
    /// Bar where the pointer started to drag.
    anchor: Option<usize>,
}

impl RustyEvents {
    /// Calculates the figures of the current query in the background.
    pub(super) fn analyse(&mut self) {
        self.analysis_job = None;
        self.analysis_job = Some(self.service.analyse(&self.request));
    }

    /// Obtains the figures if they are free, or if the view or the user needs them.
    ///
    /// Reading every event of a query takes seconds of processor time in large
    /// channels, so by default it waits for a request.
    pub(super) fn summarize(&mut self) {
        let ready = matches!(self.page_state, PageState::Ready);
        if self.analysis.is_none()
            && ready
            && self.previous.is_empty()
            && self.older.is_none()
            && self.live.is_none()
        {
            // The only page already holds every match.
            let mut analysis = Analysis::default();
            for event in &self.rows {
                analysis.add(event.clone());
            }
            analysis.complete = true;
            self.analysis = Some(analysis);
        } else if self.analysis.is_none()
            && self.analysis_job.is_none()
            && ready
            && (self.grouped || (self.preferences.automatic_summary && self.preferences.statistics))
        {
            self.analyse();
        }
        self.update_summary();
    }

    /// Number of matches that Windows already reported, for queries without filters.
    fn known_total(&self) -> Option<u64> {
        if *self.request.filter() != EventFilter::default() || !self.failures.is_empty() {
            return None;
        }
        self.request
            .channels()
            .map(|name| {
                let channel = self.catalog.channels.iter().find(|it| it.name == *name);
                let file = self.files.iter().find(|file| file.path == *name);
                channel
                    .and_then(|channel| channel.records())
                    .or_else(|| file?.records.ok())
            })
            .sum()
    }

    /// Number of matches, if it is known without reading more events.
    pub(super) fn total(&self) -> Option<u64> {
        match &self.analysis {
            Some(analysis) => (analysis.complete && !analysis.truncated).then_some(analysis.total),
            None => self.known_total(),
        }
    }

    pub(super) fn poll_analysis(&mut self) {
        let mut changed = false;
        while let Some(result) = super::poll_once(self.analysis_job.as_ref()) {
            changed = true;
            match result {
                Ok(analysis) => {
                    if analysis.complete {
                        self.analysis_job = None;
                    }
                    self.analysis = Some(analysis);
                }
                Err(error) => {
                    tracing::debug!(kind = ?error.kind, "analysis failed");
                    self.analysis_job = None;
                }
            }
        }
        if changed {
            self.update_summary();
            self.count_new();
        }
    }

    pub(super) fn update_summary(&mut self) {
        let empty = Analysis::default();
        let analysis = self.analysis.as_ref().unwrap_or(&empty);
        let summary = &mut self.summary;
        summary.bars = analysis.bars(BARS);
        let groups = || analysis.groups.values();
        let ticks = |time: &EventTime| time.filetime();
        summary.span = groups()
            .filter_map(|group| group.first)
            .min_by_key(ticks)
            .zip(groups().filter_map(|group| group.last).max_by_key(ticks));
        if !self.grouped {
            summary.groups.clear();
            return;
        }
        summary.groups = analysis
            .groups
            .iter()
            .map(|(key, occurrences)| (key.clone(), *occurrences))
            .collect();
        let last = |group: &Occurrences| group.last.map(EventTime::filetime);
        let order = summary.order;
        // The name makes the order stable between updates.
        summary.groups.sort_unstable_by(|(a_key, a), (b_key, b)| {
            let main = match order {
                GroupOrder::Count => b.count.cmp(&a.count).then(last(b).cmp(&last(a))),
                GroupOrder::Last => last(b).cmp(&last(a)).then(b.count.cmp(&a.count)),
            };
            let name = |key: &GroupKey| (key.channel.clone(), key.event_id, key.level);
            main.then_with(|| name(a_key).cmp(&name(b_key)))
                .then_with(|| a_key.provider.cmp(&b_key.provider))
        });
        let counted: u64 = summary.groups.iter().map(|(_, group)| group.count).sum();
        summary.limited = counted < analysis.total;
    }

    /// Total, severity and timeline over the table.
    pub(super) fn summary_strip(&mut self, ui: &mut Ui) {
        if !self.preferences.statistics && !self.grouped {
            return;
        }
        let mut level = None;
        let mut calculate = false;
        ui.horizontal_wrapped(|ui| {
            // Texts and buttons of the same height stay aligned.
            ui.spacing_mut().button_padding.y = 1.0;
            let running = self.analysis_job.is_some();
            let Some(analysis) = &self.analysis else {
                if running {
                    ui.spinner();
                    ui.colored_label(theme::muted(), text::counting());
                    if ui.small_button(text::cancel()).clicked() {
                        self.analysis_job = None;
                    }
                } else if matches!(self.page_state, PageState::Ready) {
                    if let Some(total) = self.known_total().filter(|_| self.live.is_none()) {
                        ui.strong(text::total(total, false));
                    }
                    calculate = ui
                        .button(text::calculate_summary())
                        .on_hover_text(text::calculate_summary_hint())
                        .clicked();
                }
                return;
            };
            let partial = !analysis.complete || analysis.truncated;
            let total = RichText::new(text::total(analysis.total, partial)).strong();
            let total = ui.label(total);
            if partial && !running {
                total.on_hover_text(text::partial());
            }
            if running {
                ui.spinner();
                if ui.small_button(text::cancel()).clicked() {
                    self.analysis_job = None;
                }
            }
            for (severity, count) in &analysis.levels {
                let active = severity.is_some() && self.inputs.level == *severity;
                let label = format!("{}: {}", text::level(*severity), text::number(*count));
                let color = theme::level_color(*severity);
                let label = RichText::new(label).size(12.0).color(color);
                let chip = ui
                    .add_enabled(severity.is_some(), Button::selectable(active, label))
                    .on_hover_text(text::level_hint());
                if chip.clicked() {
                    level = Some(if active { None } else { *severity });
                }
            }
        });
        if calculate {
            self.analyse();
        }
        if self.analysis.is_none() && self.analysis_job.is_none() {
            ui.add_space(4.0);
            return;
        }
        let range = self.timeline(ui);
        ui.add_space(4.0);
        if let Some(level) = level {
            self.inputs.level = level;
            self.apply_filters();
        } else if let Some((start, end)) = range {
            self.push_view();
            self.inputs.from = self.clock.input(start);
            // The field includes the whole second that it names.
            self.inputs.until = EventTime::from_filetime(end.filetime() - TICKS_PER_SECOND)
                .map_or(String::new(), |time| self.clock.input(time));
            self.filters_open = true;
            self.run();
        }
    }

    /// Paints the bars and returns the interval that the user chose.
    fn timeline(&mut self, ui: &mut Ui) -> Option<(EventTime, EventTime)> {
        // The space is reserved so that the table does not move when the figures arrive.
        let size = vec2(ui.available_width(), BARS_HEIGHT + 14.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let clock = &self.clock;
        let summary = &mut self.summary;
        let bars = &summary.bars;
        let (first, last) = summary.span?;
        let plot = Rect::from_min_size(rect.min, vec2(rect.width(), BARS_HEIGHT));
        let painter = ui.painter_at(rect);
        painter.rect_filled(plot, 0.0, theme::field());
        let step = plot.width() / bars.len() as f32;
        let highest = bars
            .iter()
            .map(|bar| bar.counts.iter().sum::<u64>())
            .max()?;
        for (index, bar) in bars.iter().enumerate() {
            let left = plot.left() + index as f32 * step;
            let total: u64 = bar.counts.iter().sum();
            if total == 0 {
                continue;
            }
            // The square root keeps quiet days visible next to a burst.
            let share = (total as f32 / highest.max(1) as f32).sqrt();
            let height = (share * BARS_HEIGHT).max(3.0);
            // One error stays visible among thousands of other events.
            let part = |count: u64, least: f32| {
                let least = if count > 0 { least } else { 0.0 };
                (height * count as f32 / total as f32).max(least)
            };
            let errors = part(bar.counts[0], 2.0);
            let warnings = part(bar.counts[1], 1.0).min(height - errors);
            let gap = if step > 3.0 { 1.0 } else { 0.0 };
            let mut bottom = plot.bottom();
            for (height, color) in [
                (errors, theme::error()),
                (warnings, theme::warning()),
                (height - errors - warnings, theme::border()),
            ] {
                let area = Rect::from_min_max(
                    pos2(left, bottom - height),
                    pos2(left + step - gap, bottom),
                );
                painter.rect_filled(area, 0.0, color);
                bottom -= height;
            }
        }
        let font = FontId::proportional(10.0);
        let axis = |x, align, time: EventTime| {
            let position = pos2(x, plot.bottom() + 1.0);
            painter.text(
                position,
                align,
                &clock.show(time).text,
                font.clone(),
                theme::hint(),
            );
        };
        axis(plot.left(), Align2::LEFT_TOP, first);
        axis(plot.right(), Align2::RIGHT_TOP, last);

        let bar_at = |x: f32| (((x - plot.left()) / step).max(0.0) as usize).min(bars.len() - 1);
        let pointer = response
            .interact_pointer_pos()
            .or(response.hover_pos())
            .map(|position| bar_at(position.x));
        if response.drag_started() {
            let origin = ui.input(|input| input.pointer.press_origin());
            summary.anchor = origin.map(|position| bar_at(position.x)).or(pointer);
        }
        let pointer = pointer?;
        let anchor = summary.anchor.unwrap_or(pointer).min(bars.len() - 1);
        let (from, to) = (anchor.min(pointer), anchor.max(pointer));
        let selection = Rect::from_min_max(
            pos2(plot.left() + from as f32 * step, plot.top()),
            pos2(plot.left() + (to + 1) as f32 * step, plot.bottom()),
        );
        painter.rect_filled(selection, 0.0, theme::accent().gamma_multiply(0.18));
        let range = (bars[from].start, bars[to].end);
        let finished = response.clicked() || response.drag_stopped();
        let mut counts = [0; 3];
        for bar in &bars[from..=to] {
            for (total, count) in counts.iter_mut().zip(bar.counts) {
                *total += count;
            }
        }
        response.on_hover_text_at_pointer(text::interval(
            &clock.show(range.0).text,
            &clock.show(range.1).text,
            counts,
        ));
        if finished {
            summary.anchor = None;
            return Some(range);
        }
        None
    }

    /// One row per repeated event. The events themselves stay one click away.
    pub(super) fn group_table(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let full = ui.available_width();
        let channel = if self.request.channels().count() > 1 {
            (full * 0.22).clamp(110.0, 240.0)
        } else {
            0.0
        };
        // A narrow window keeps the columns that sort the table and leaves out the first date.
        let (count, id, first) = if full < 720.0 {
            (60.0, 52.0, 0.0)
        } else {
            (84.0, 60.0, 134.0)
        };
        let provider = (full - count - id - first - 134.0 - LEVEL - ICON - channel).max(40.0);
        let widths = [ICON, LEVEL, count, id, provider, channel, first, 134.0];
        let mark = |order| {
            if self.summary.order == order {
                " ⬇"
            } else {
                ""
            }
        };
        let local = self.clock.is_local();
        let count = format!("{}{}", text::occurrences(), mark(GroupOrder::Count));
        let last = format!("{}{}", text::last_seen(local), mark(GroupOrder::Last));
        let titles = [
            "",
            text::severity(),
            count.as_str(),
            text::event_id(),
            text::provider(),
            if channel > 0.0 { text::channel() } else { "" },
            &text::first_seen(local),
            &last,
        ];
        let cells: Vec<_> = titles
            .into_iter()
            .zip(widths)
            .map(|(title, width)| (title, theme::muted(), width))
            .collect();
        let (rect, response) = theme::header(ui, &cells);
        let response = response.on_hover_text(text::group_order_hint());
        if response.clicked()
            && let Some(position) = response.interact_pointer_pos()
        {
            self.summary.order =
                if (ICON + LEVEL..ICON + LEVEL + widths[2]).contains(&(position.x - rect.left())) {
                    GroupOrder::Count
                } else if position.x > rect.right() - widths[7] {
                    GroupOrder::Last
                } else {
                    self.summary.order
                };
            self.update_summary();
        }
        if self.summary.limited {
            ui.colored_label(theme::warning(), text::groups_limited());
        }
        if self.summary.groups.is_empty() && self.analysis.is_some() && self.analysis_job.is_none()
        {
            ui.add_space(12.0);
            ui.label(text::no_events());
        }
        let mut chosen = None;
        ScrollArea::vertical()
            .id_salt("groups")
            .auto_shrink([false, false])
            .show_rows(
                ui,
                theme::ROW_HEIGHT,
                self.summary.groups.len(),
                |ui, range| {
                    for index in range {
                        let (key, group) = &self.summary.groups[index];
                        let count = text::number(group.count);
                        let level = text::level(key.level);
                        let event_id = key.event_id.to_string();
                        let time = |time: Option<EventTime>| time.map(|time| self.clock.show(time));
                        let (first, last) = (time(group.first), time(group.last));
                        let [first, last] = [&first, &last]
                            .map(|time| time.as_ref().map_or(text::MISSING, |time| &time.text));
                        // Two names can only be shortened to the same one across channels.
                        let provider = if channel > 0.0 || provider < 260.0 {
                            text::short_name(&key.provider)
                        } else {
                            &key.provider
                        };
                        let texts = [
                            ("", theme::ink()),
                            (level.as_str(), theme::ink()),
                            (&count, theme::ink()),
                            (&event_id, theme::ink()),
                            (provider, theme::ink()),
                            (
                                text::log_name(text::short_name(&key.channel)),
                                theme::muted(),
                            ),
                            (first, theme::muted()),
                            (last, theme::ink()),
                        ];
                        let cells: Vec<_> = texts
                            .into_iter()
                            .zip(widths)
                            .map(|((text, color), width)| (text, color, width))
                            .collect();
                        let row = theme::row(ui, index, false, &cells);
                        level_icon(ui, row.rect, key.level);
                        if row.clicked() {
                            chosen = Some(key.clone());
                        }
                    }
                },
            );
        if let Some(key) = chosen {
            self.push_view();
            self.grouped = false;
            self.scope = Scope::Channels(vec![key.channel]);
            self.inputs.event_id = key.event_id.to_string();
            self.inputs.provider = key.provider.into();
            self.inputs.level = key.level;
            self.filters_open = true;
            self.run();
        }
    }
}
