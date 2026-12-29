//! Reception of new events over the visible query.

use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{self, RichText, Ui};
use rustyevents::{
    analysis::Analysis,
    domain::{EventSummary, TraceError},
    service::{LiveUpdate, Request},
};

use super::{PageState, RustyEvents, Scope, is_channel, poll_once, text, theme};

/// Rows kept while events arrive. The oldest ones leave the table, not Windows.
const MAX_ROWS: usize = 10_000;
/// Events held while paused. If more arrive, resuming repeats the query.
const MAX_PENDING: usize = 10_000;
/// Rows that can carry the mark of a new event.
const MAX_RECENT: usize = 512;
const RECENT_TIME: Duration = Duration::from_secs(10);

/// State of the subscription that feeds the table.
#[derive(Default)]
pub(super) struct Live {
    job: Option<Request<LiveUpdate>>,
    error: Option<TraceError>,
    /// Channels that do not admit a subscription.
    failures: Vec<(Arc<str>, TraceError)>,
    paused: bool,
    /// Events received but not shown yet.
    pending: VecDeque<EventSummary>,
    overflowed: bool,
    received: u64,
    /// Events added above the visible rows.
    unseen: usize,
    recent: VecDeque<(Instant, Arc<str>, u64)>,
    /// Events shown while the figures were still being calculated.
    uncounted: Vec<EventSummary>,
}

impl Live {
    pub(super) fn is_recent(&self, event: &EventSummary) -> bool {
        self.recent
            .iter()
            .any(|(_, channel, record)| *record == event.record_id && *channel == event.channel)
    }
}

impl RustyEvents {
    pub(super) fn toggle_live(&mut self) {
        self.live = match self.live {
            Some(_) => None,
            None => Some(Live::default()),
        };
        self.pending_selection = self.selected.clone();
        self.run();
    }

    /// Subscribes first. The page is read once no event can be lost in between.
    pub(super) fn start_live(&mut self) {
        self.reset_page();
        // The old subscription has to end before its worker accepts another.
        self.live = None;
        let channels = match &self.scope {
            Scope::All => self
                .catalog
                .channels
                .iter()
                .filter(|channel| channel.subscribable())
                .map(|channel| channel.name.clone())
                .collect(),
            // Files do not receive events.
            Scope::Channels(channels) => channels
                .iter()
                .filter(|name| is_channel(name))
                .cloned()
                .collect(),
        };
        let mut live = Live::default();
        match self.service.live(channels, self.request.filter().clone()) {
            Ok(job) => live.job = Some(job),
            Err(error) => {
                live.error = Some(error);
                self.load(self.request.clone());
            }
        }
        self.live = Some(live);
    }

    pub(super) fn poll_live(&mut self, ctx: &egui::Context) {
        let Some(live) = &mut self.live else {
            return;
        };
        let mut load = false;
        let mut waiting = true;
        for _ in 0..8 {
            match poll_once(live.job.as_ref()) {
                Some(Ok(LiveUpdate::Started(failures))) => {
                    live.failures = failures;
                    load = true;
                }
                Some(Ok(LiveUpdate::Events(events))) => {
                    live.received += events.len() as u64;
                    live.pending.extend(events);
                    let excess = live.pending.len().saturating_sub(MAX_PENDING);
                    live.pending.drain(..excess);
                    live.overflowed |= excess > 0;
                }
                Some(Err(error)) => {
                    // Without a subscription the table still shows the stored events.
                    load = live.job.take().is_some() && self.rows.is_empty();
                    live.error = Some(error);
                }
                None => {
                    waiting = false;
                    break;
                }
            }
        }
        if waiting {
            ctx.request_repaint();
        }
        while live
            .recent
            .front()
            .is_some_and(|(arrived, ..)| arrived.elapsed() >= RECENT_TIME)
        {
            live.recent.pop_front();
        }
        if let Some((arrived, ..)) = live.recent.front() {
            ctx.request_repaint_after(RECENT_TIME.saturating_sub(arrived.elapsed()));
        }
        if load {
            self.load(self.request.clone());
        }
        self.show_pending();
    }

    fn show_pending(&mut self) {
        let Some(live) = &mut self.live else {
            return;
        };
        if live.paused || live.pending.is_empty() || matches!(self.page_state, PageState::Loading) {
            return;
        }
        if live.overflowed {
            self.run();
            return;
        }
        let mut inserted = 0;
        for event in live.pending.drain(..) {
            if !insert(&mut self.rows, &event) {
                continue;
            }
            inserted += 1;
            if live.recent.len() == MAX_RECENT {
                live.recent.pop_front();
            }
            let mark = (Instant::now(), event.channel.clone(), event.record_id);
            live.recent.push_back(mark);
            live.uncounted.push(event);
        }
        self.rows.truncate(MAX_ROWS);
        if self.scroll_offset >= 1.0 {
            // The rows being read stay in place.
            self.scroll_to = Some(self.scroll_offset + inserted as f32 * theme::ROW_HEIGHT);
            live.unseen += inserted;
        }
        self.count_new();
    }

    /// Adds the new events to figures that are already complete.
    pub(super) fn count_new(&mut self) {
        let Some(live) = &mut self.live else {
            return;
        };
        if live.uncounted.is_empty() {
            return;
        }
        let failed = matches!(self.page_state, PageState::Failed(_));
        if self.analysis_job.is_none() && self.analysis.is_none() && !failed {
            // Nobody has asked for the figures. They will include these events if someone does.
            live.uncounted.clear();
        } else if self.analysis_job.is_none() {
            // A search without an index has no figures of its own.
            let analysis = self.analysis.get_or_insert_with(|| {
                let mut empty = Analysis::default();
                empty.complete = true;
                empty
            });
            for event in live.uncounted.drain(..) {
                if !analysis.includes(&event) {
                    analysis.add(event);
                }
            }
            self.update_summary();
        } else if live.uncounted.len() > MAX_PENDING {
            live.uncounted.clear();
            self.analyse();
        }
    }

    /// Controls that replace the pages while events are being received.
    pub(super) fn live_controls(&mut self, ui: &mut Ui) {
        let Some(live) = &mut self.live else {
            return;
        };
        // Laid out from right to left.
        let label = if live.paused {
            text::resume()
        } else {
            text::pause()
        };
        if live.job.is_some() && ui.button(label).clicked() {
            live.paused = !live.paused;
        }
        let (status, color) = match (live.error, live.paused) {
            // The query usually fails for the same reason and is already explained.
            (Some(_), _) if matches!(self.page_state, PageState::Failed(_)) => {
                (String::new(), theme::error())
            }
            (Some(error), _) => (text::error(error), theme::error()),
            (None, true) => (text::live_paused(live.pending.len()), theme::warning()),
            (None, false) => (text::live_received(live.received), theme::accent()),
        };
        ui.scope(|ui| {
            // A long error leaves room for the title.
            ui.set_max_width(ui.available_width() * 0.6);
            ui.add(egui::Label::new(RichText::new(status).color(color)).truncate());
        });
        if self.scroll_offset < 1.0 {
            live.unseen = 0;
        }
        if live.unseen > 0 && ui.button(text::unseen(live.unseen)).clicked() {
            live.unseen = 0;
            self.scroll_to = Some(0.0);
        }
        if !live.failures.is_empty() {
            let label = text::unsubscribed(live.failures.len());
            ui.colored_label(theme::warning(), label).on_hover_ui(|ui| {
                for (channel, error) in live.failures.iter().take(12) {
                    ui.label(format!("{channel}: {}", text::error(*error)));
                }
            });
        }
    }
}

/// Places a new event among rows that go from newest to oldest.
///
/// Returns false if the page already contained it.
fn insert(rows: &mut VecDeque<EventSummary>, event: &EventSummary) -> bool {
    let ticks = |event: &EventSummary| event.time.map(|time| time.filetime());
    let mut position = rows.len();
    for (index, row) in rows.iter().enumerate() {
        // The record order prevails within a channel, even if the clock changes.
        let older = if row.channel == event.channel {
            if row.record_id == event.record_id {
                return false;
            }
            row.record_id < event.record_id
        } else {
            ticks(row) < ticks(event)
        };
        if older {
            position = index;
            break;
        }
    }
    rows.insert(position, event.clone());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustyevents::domain::EventTime;

    fn event(channel: &str, record_id: u64, seconds: u64) -> EventSummary {
        EventSummary {
            channel: channel.into(),
            record_id,
            event_id: 1,
            provider: "Test".into(),
            level: None,
            task: 0,
            time: EventTime::from_filetime((10_000_000_000 + seconds) * 10_000_000),
            computer: "Test".into(),
        }
    }

    #[test]
    fn new_events_take_their_place_once() {
        let mut rows = VecDeque::new();
        for new in [
            event("A", 1, 10),
            event("B", 7, 20),
            event("A", 2, 15),
            // The clock went back, but it is the newest record of its channel.
            event("A", 3, 5),
        ] {
            assert!(insert(&mut rows, &new));
            assert!(!insert(&mut rows, &new));
        }
        let order: Vec<_> = rows.iter().map(|row| row.record_id).collect();
        assert_eq!(order, [7, 3, 2, 1]);
    }
}
