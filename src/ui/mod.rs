//! Native egui presentation. All event operations use the application service.

mod text;

use std::{
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2,
};
use wintrace::{
    domain::{ErrorKind, EventDetail, EventFilter, EventSummary, EventTime, TraceError},
    eventlog::{PRIMARY_CHANNELS, PageEdges, PageRequest},
    indexer::{IndexConfig, IndexState},
    service::{EventService, PageUpdate, Request},
};

const BASE: Color32 = Color32::from_rgb(16, 23, 31);
const PANEL: Color32 = Color32::from_rgb(22, 32, 43);
const FIELD: Color32 = Color32::from_rgb(8, 15, 23);
const STRIPE: Color32 = Color32::from_rgb(19, 28, 38);
const BORDER: Color32 = Color32::from_rgb(51, 70, 87);
const INK: Color32 = Color32::from_rgb(233, 241, 247);
const MUTED: Color32 = Color32::from_rgb(169, 188, 203);
const HINT: Color32 = Color32::from_rgb(120, 138, 153);
const ACCENT: Color32 = Color32::from_rgb(118, 228, 198);
const SELECTED: Color32 = Color32::from_rgb(32, 66, 66);
const WARNING: Color32 = Color32::from_rgb(255, 206, 132);
const ERROR: Color32 = Color32::from_rgb(255, 161, 167);
const ROW_HEIGHT: f32 = 26.0;
/// Pause after the last keystroke before a search starts.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
const SLOW_FRAME_SECONDS: f32 = 0.016;

enum PageState {
    /// A text search is waiting for the channel's index to have events.
    NoIndex,
    Loading,
    Ready(PageEdges),
    Cancelled,
    Failed(TraceError),
}

#[derive(Clone, Copy, PartialEq)]
enum DetailTab {
    Message,
    Xml,
}

/// Filter fields as typed, before validation.
#[derive(Default)]
struct FilterInputs {
    search: String,
    event_id: String,
    level: Option<u8>,
    provider: String,
    computer: String,
    from: String,
    until: String,
}

impl FilterInputs {
    fn parse(&self) -> Result<EventFilter, &'static str> {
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
}

pub(super) struct WinTrace {
    /// Process start, until the first events are painted.
    started: Option<Instant>,
    service: EventService,
    catalog_job: Option<Request<Vec<String>>>,
    catalog: Result<Vec<String>, TraceError>,
    channel_search: String,
    /// Catalog positions that match `channel_search`.
    visible_channels: Vec<usize>,
    request: PageRequest,
    page_job: Option<Request<PageUpdate>>,
    page_state: PageState,
    rows: Vec<EventSummary>,
    scroll_revision: u64,
    inputs: FilterInputs,
    invalid_input: Option<&'static str>,
    search_edited: Option<Instant>,
    /// The visible search ran before the index was up to date.
    awaiting_index: bool,
    selected: Option<u64>,
    detail_job: Option<Request<EventDetail>>,
    detail: Option<Result<EventDetail, TraceError>>,
    tab: DetailTab,
}

impl WinTrace {
    pub(super) fn new(
        cc: &eframe::CreationContext<'_>,
        started: Instant,
    ) -> Result<Self, TraceError> {
        let ctx = cc.egui_ctx.clone();
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(INK);
        visuals.panel_fill = BASE;
        visuals.extreme_bg_color = FIELD;
        visuals.widgets.inactive.bg_fill = PANEL;
        visuals.widgets.inactive.weak_bg_fill = PANEL;
        visuals.widgets.hovered.bg_fill = BORDER;
        visuals.widgets.hovered.weak_bg_fill = BORDER;
        visuals.selection.bg_fill = SELECTED;
        visuals.selection.stroke.color = ACCENT;
        ctx.set_visuals(visuals);

        let service = EventService::new(IndexConfig::from_env(), move || ctx.request_repaint())?;
        let request = PageRequest::first(PRIMARY_CHANNELS[0], EventFilter::default());
        let page_job = Some(service.page(request.clone()));
        let catalog_job = Some(service.channels());
        Ok(Self {
            started: Some(started),
            service,
            catalog_job,
            page_job,
            request,
            catalog: Ok(Vec::new()),
            channel_search: String::new(),
            visible_channels: Vec::new(),
            page_state: PageState::Loading,
            rows: Vec::new(),
            scroll_revision: 0,
            inputs: FilterInputs::default(),
            invalid_input: None,
            search_edited: None,
            awaiting_index: false,
            selected: None,
            detail_job: None,
            detail: None,
            tab: DetailTab::Message,
        })
    }

    fn start_page(&mut self, request: PageRequest) {
        self.page_job.take();
        self.detail_job.take();
        self.detail = None;
        self.selected = None;
        self.rows.clear();
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        let index = self.service.index_state(request.channel());
        let searching = request.filter().text.is_some();
        self.awaiting_index = searching && matches!(index, None | Some(IndexState::Syncing(_)));
        if searching && matches!(index, None | Some(IndexState::Syncing(0))) {
            self.page_state = PageState::NoIndex;
        } else {
            self.page_job = Some(self.service.page(request.clone()));
            self.page_state = PageState::Loading;
        }
        self.request = request;
    }

    /// Repeats the current query from its newest page.
    fn restart_page(&mut self) {
        self.start_page(PageRequest::first(
            self.request.channel(),
            self.request.filter().clone(),
        ));
    }

    fn apply_filters(&mut self) {
        self.search_edited = None;
        match self.inputs.parse() {
            Ok(filter) => {
                self.invalid_input = None;
                self.start_page(PageRequest::first(self.request.channel(), filter));
            }
            Err(message) => self.invalid_input = Some(message),
        }
    }

    fn filter_catalog(&mut self) {
        let term = self.channel_search.to_lowercase();
        self.visible_channels = self
            .catalog
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, channel)| {
                !PRIMARY_CHANNELS
                    .iter()
                    .any(|name| channel.eq_ignore_ascii_case(name))
                    && channel.to_lowercase().contains(&term)
            })
            .map(|(index, _)| index)
            .collect();
    }

    fn select(&mut self, index: usize) {
        let event = &self.rows[index];
        if self.selected == Some(event.record_id) {
            return;
        }
        self.detail_job.take();
        self.detail = None;
        self.selected = Some(event.record_id);
        self.tab = DetailTab::Message;
        self.detail_job = Some(
            self.service
                .detail(self.request.channel().to_owned(), event.clone()),
        );
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(result) = poll_once(self.catalog_job.as_ref()) {
            self.catalog = result;
            self.catalog_job = None;
            self.filter_catalog();
        }
        if let Some(result) = poll_once(self.detail_job.as_ref()) {
            self.detail = Some(result);
            self.detail_job = None;
        }
        if let Some(edited) = self.search_edited {
            match SEARCH_DEBOUNCE.checked_sub(edited.elapsed()) {
                Some(rest) if !rest.is_zero() => ctx.request_repaint_after(rest),
                _ => self.apply_filters(),
            }
        }
        if self.awaiting_index && self.selected.is_none() {
            let index = self.service.index_state(self.request.channel());
            let refresh = match self.page_state {
                PageState::NoIndex => !matches!(index, None | Some(IndexState::Syncing(0))),
                // Later pages stay in place, since repeating the query returns to the first.
                PageState::Ready(PageEdges { newer: None, .. }) => {
                    !matches!(index, None | Some(IndexState::Syncing(_)))
                }
                _ => false,
            };
            if refresh {
                self.restart_page();
            }
        }
        for _ in 0..4 {
            match poll_once(self.page_job.as_ref()) {
                Some(Ok(PageUpdate::Batch(batch))) => self.rows.extend(batch),
                Some(Ok(PageUpdate::Finished(edges))) => {
                    self.page_state = PageState::Ready(edges);
                    self.page_job = None;
                }
                Some(Err(error)) => {
                    self.page_state = PageState::Failed(error);
                    self.page_job = None;
                }
                None => break,
            }
        }
        if self.page_job.is_some() || self.detail_job.is_some() || self.catalog_job.is_some() {
            // Also detects an unexpectedly disconnected worker with no output to wake the UI.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn channels(&mut self, ctx: &egui::Context) {
        let mut choose = None;
        egui::SidePanel::left("channels")
            .exact_width(206.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::same(13)),
            )
            .show(ctx, |ui| {
                ui.heading(text::CHANNELS);
                ui.add_space(8.0);
                for channel in PRIMARY_CHANNELS {
                    if channel_button(ui, self.request.channel(), channel) {
                        choose = Some(channel.to_owned());
                    }
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new(text::OTHER_CHANNELS).color(MUTED));
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.channel_search)
                        .hint_text(hint(text::CHANNEL_SEARCH))
                        .desired_width(ui.available_width()),
                );
                if search.changed() {
                    self.filter_catalog();
                }

                match &self.catalog {
                    _ if self.catalog_job.is_some() => {
                        ui.label(text::LOADING_CHANNELS);
                    }
                    Err(error) => {
                        ui.colored_label(ERROR, text::error(*error));
                    }
                    Ok(catalog) => {
                        let visible = &self.visible_channels;
                        if visible.is_empty() {
                            ui.label(text::EMPTY_CATALOG);
                        }
                        ScrollArea::vertical().id_salt("catalog").show_rows(
                            ui,
                            22.0,
                            visible.len(),
                            |ui, range| {
                                for index in range {
                                    let channel = &catalog[visible[index]];
                                    if channel_button(ui, self.request.channel(), channel) {
                                        choose = Some(channel.clone());
                                    }
                                }
                            },
                        );
                    }
                }
            });
        if let Some(channel) = choose
            && channel != self.request.channel()
        {
            self.start_page(PageRequest::first(channel, self.request.filter().clone()));
        }
    }

    fn index_controls(&mut self, ui: &mut Ui) {
        let state = self.service.index_state(self.request.channel());
        match state {
            None => {
                if ui
                    .button(text::ENABLE_INDEX)
                    .on_hover_text(text::INDEX_SCOPE)
                    .clicked()
                {
                    self.service.enable_index(self.request.channel());
                }
                return;
            }
            Some(IndexState::Syncing(count)) => {
                ui.colored_label(MUTED, text::index_syncing(count));
            }
            Some(IndexState::Ready(count)) => {
                ui.colored_label(MUTED, text::index_ready(count));
            }
            Some(IndexState::Failed(error)) => {
                ui.colored_label(ERROR, text::error(error));
            }
            Some(IndexState::Disabled) => {}
        }
        if ui
            .button(text::REMOVE_INDEX)
            .on_hover_text(text::INDEX_SCOPE)
            .clicked()
        {
            // Ending a running search first releases the files.
            self.page_job.take();
            self.service.remove_index(self.request.channel());
            self.restart_page();
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let title = egui::Label::new(RichText::new(self.request.channel()).size(22.0).strong())
                .truncate();
            ui.add(title).on_hover_text(self.request.channel());
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(text::SEARCH);
            let search = ui
                .add(
                    egui::TextEdit::singleline(&mut self.inputs.search)
                        .hint_text(hint(text::SEARCH_HINT))
                        .desired_width(290.0),
                )
                .labelled_by(label.id);
            if search.changed() {
                self.search_edited = Some(Instant::now());
            }
            if search.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                self.apply_filters();
            }
            self.index_controls(ui);
        });
        ui.add_space(4.0);
        let (mut enter, mut changed) = (false, false);
        let (mut apply, mut clear, mut refresh) = (false, false, false);
        let mut field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str, width| {
            let label = ui.label(label);
            let field = ui
                .add(
                    egui::TextEdit::singleline(value)
                        .hint_text(self::hint(hint))
                        .desired_width(width),
                )
                .labelled_by(label.id);
            changed |= field.changed();
            enter |= field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        };
        let inputs = &mut self.inputs;
        ui.horizontal_wrapped(|ui| {
            field(ui, text::EVENT_ID, &mut inputs.event_id, text::ALL, 48.0);
            let level_label = ui.label(text::SEVERITY);
            egui::ComboBox::from_id_salt("severity")
                .selected_text(text::filter_level(inputs.level))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut inputs.level, None, text::filter_level(None));
                    for (level, label) in text::LEVELS {
                        ui.selectable_value(&mut inputs.level, Some(level), label);
                    }
                })
                .response
                .labelled_by(level_label.id);
            field(
                ui,
                text::PROVIDER,
                &mut inputs.provider,
                text::EXACT_NAME,
                200.0,
            );
            field(
                ui,
                text::COMPUTER,
                &mut inputs.computer,
                text::EXACT_NAME,
                120.0,
            );
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            field(ui, text::FROM, &mut inputs.from, text::TIME_HINT, 130.0);
            field(ui, text::UNTIL, &mut inputs.until, text::TIME_HINT, 130.0);
            apply = ui.button(text::APPLY).clicked();
            clear = ui.button(text::CLEAR).clicked();
            refresh = ui.button(text::REFRESH).clicked();
        });
        if changed {
            self.invalid_input = None;
        }
        if clear {
            self.inputs = FilterInputs::default();
        }
        if apply || clear || enter {
            self.apply_filters();
        } else if refresh {
            self.service.sync_indexes();
            self.restart_page();
        }
        if let Some(message) = self.invalid_input {
            ui.colored_label(ERROR, message);
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let edges = match self.page_state {
                PageState::Ready(edges) => edges,
                _ => PageEdges::default(),
            };
            for (label, cursor) in [(text::RECENT, edges.newer), (text::OLDER, edges.older)] {
                if ui
                    .add_enabled(cursor.is_some(), egui::Button::new(label))
                    .clicked()
                    && let Some(cursor) = cursor
                {
                    self.start_page(self.request.resume(cursor));
                }
            }
            match self.page_state {
                PageState::Loading => {
                    if ui.button(text::CANCEL).clicked() {
                        self.page_job.take();
                        self.page_state = PageState::Cancelled;
                    }
                    ui.spinner();
                    ui.label(text::LOADING);
                }
                PageState::Cancelled => {
                    ui.colored_label(WARNING, text::CANCELLED);
                }
                PageState::Failed(error) => {
                    ui.colored_label(ERROR, text::error(error));
                }
                PageState::Ready(_) | PageState::NoIndex => {}
            }
            ui.colored_label(MUTED, text::page_count(self.rows.len()));
        });
        ui.add_space(8.0);
    }

    fn table(&mut self, ui: &mut Ui) {
        let selected = self.selected;
        let mut chosen = None;
        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
        paint_row(
            ui,
            header,
            PANEL,
            [
                (text::SEVERITY, MUTED),
                (text::UTC, MUTED),
                (text::PROVIDER, MUTED),
                (text::EVENT_ID, MUTED),
                (text::RECORD, MUTED),
            ],
        );
        if self.rows.is_empty() && matches!(self.page_state, PageState::Ready(_)) {
            ui.add_space(10.0);
            ui.label(text::NO_EVENTS);
        }
        if matches!(self.page_state, PageState::NoIndex) {
            ui.add_space(10.0);
            if self.service.index_state(self.request.channel()).is_some() {
                ui.label(text::INDEX_STARTING);
            } else {
                ui.label(text::INDEX_NEEDED);
                ui.colored_label(MUTED, text::INDEX_SCOPE);
            }
        }
        let mut narrowed = false;
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt(("events", self.scroll_revision))
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, self.rows.len(), |ui, range| {
                for row in range {
                    let index = if self.request.ascending() {
                        self.rows.len() - 1 - row
                    } else {
                        row
                    };
                    let event = &self.rows[index];
                    let active = selected == Some(event.record_id);
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
                    let time = event
                        .time
                        .map_or_else(|| text::MISSING.into(), |time| time.to_string());
                    let level = text::level(event.level);
                    let event_id = event.event_id.to_string();
                    let record = event.record_id.to_string();
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            active,
                            format!(
                                "{level} · {time} · {} · {event_id} · {record}",
                                event.provider
                            ),
                        )
                    });
                    let fill = if active || response.has_focus() {
                        SELECTED
                    } else if response.hovered() {
                        PANEL
                    } else if row % 2 == 0 {
                        STRIPE
                    } else {
                        BASE
                    };
                    paint_row(
                        ui,
                        rect,
                        fill,
                        [
                            (&level, level_color(event.level)),
                            (&time, INK),
                            (&event.provider, INK),
                            (&event_id, INK),
                            (&record, MUTED),
                        ],
                    );
                    if response.clicked() {
                        chosen = Some(index);
                    }
                    response.context_menu(|ui| {
                        let inputs = &mut self.inputs;
                        let mut chosen = true;
                        if ui.button(text::FILTER_ID).clicked() {
                            inputs.event_id = event_id;
                        } else if ui.button(text::FILTER_PROVIDER).clicked() {
                            inputs.provider = event.provider.to_string();
                        } else if ui.button(text::FILTER_LEVEL).clicked() {
                            inputs.level = event.level;
                        } else if ui.button(text::FILTER_COMPUTER).clicked() {
                            inputs.computer = event.computer.to_string();
                        } else {
                            chosen = false;
                        }
                        if chosen {
                            narrowed = true;
                            ui.close();
                        }
                    });
                    response.on_hover_text(&*event.provider);
                }
            });
        if let Some(index) = chosen {
            self.select(index);
        }
        if narrowed {
            self.apply_filters();
        }
    }

    fn details(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading(text::DETAILS);
            if let Some(event) = self
                .rows
                .iter()
                .find(|row| self.selected == Some(row.record_id))
            {
                ui.colored_label(MUTED, text::selected_event(event.event_id, event.record_id));
            }
        });
        let body = match &self.detail {
            Some(Ok(detail)) => {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, DetailTab::Message, text::MESSAGE);
                    ui.selectable_value(&mut self.tab, DetailTab::Xml, text::XML);
                });
                match self.tab {
                    DetailTab::Message => &detail.message,
                    DetailTab::Xml => &detail.xml,
                }
            }
            Some(Err(error)) => {
                ui.colored_label(ERROR, text::error(*error));
                return;
            }
            None => {
                if self.detail_job.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(text::LOADING);
                    });
                } else {
                    ui.colored_label(MUTED, text::SELECT_EVENT);
                }
                return;
            }
        };
        match body {
            Ok(body) => {
                if ui.small_button(text::COPY).clicked() {
                    ui.ctx().copy_text(body.clone());
                }
                ScrollArea::vertical()
                    .id_salt(("detail", self.selected, self.tab == DetailTab::Xml))
                    .show(ui, |ui| {
                        let content = match self.tab {
                            DetailTab::Message => RichText::new(body),
                            DetailTab::Xml => RichText::new(body).monospace(),
                        };
                        ui.add(egui::Label::new(content).wrap().selectable(true));
                    });
            }
            Err(error) => {
                let explanation = match self.tab {
                    DetailTab::Message => text::MESSAGE_UNAVAILABLE,
                    DetailTab::Xml => text::XML_UNAVAILABLE,
                };
                ui.colored_label(WARNING, explanation);
                ui.colored_label(MUTED, text::error(*error));
            }
        }
    }
}

impl eframe::App for WinTrace {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(seconds) = frame.info().cpu_usage
            && seconds > SLOW_FRAME_SECONDS
        {
            tracing::debug!(milliseconds = seconds * 1000.0, "slow frame");
        }
        self.poll(ctx);
        if !self.rows.is_empty()
            && let Some(started) = self.started.take()
        {
            tracing::debug!(
                elapsed_ms = started.elapsed().as_millis(),
                "first events ready to paint"
            );
        }
        egui::TopBottomPanel::top("title")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(16, 9)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("WinTrace").size(21.0).strong().color(ACCENT));
            });
        self.channels(ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BASE).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("details")
                    .min_height(106.0)
                    .max_height((ui.available_height() * 0.63).max(106.0))
                    .default_height(168.0)
                    .resizable(true)
                    .frame(
                        Frame::new()
                            .fill(PANEL)
                            .inner_margin(egui::Margin::same(10)),
                    )
                    .show_inside(ui, |ui| self.details(ui));
                self.controls(ui);
                self.table(ui);
            });
    }
}

fn poll_once<T>(request: Option<&Request<T>>) -> Option<Result<T, TraceError>> {
    match request?.try_recv() {
        Ok(value) => Some(value),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(TraceError {
            kind: ErrorKind::Worker,
            operation: "receive",
            hresult: None,
            context: "worker closed without a terminal result",
        })),
    }
}

/// Placeholder text, dimmer than a typed value.
fn hint(text: &str) -> RichText {
    RichText::new(text).color(HINT)
}

fn channel_button(ui: &mut Ui, current: &str, channel: &str) -> bool {
    ui.add_sized(
        [ui.available_width(), 22.0],
        egui::Button::selectable(current == channel, channel).truncate(),
    )
    .on_hover_text(channel)
    .clicked()
}

fn level_color(level: Option<u8>) -> Color32 {
    match level {
        Some(1 | 2) => ERROR,
        Some(3) => WARNING,
        Some(4) => ACCENT,
        _ => MUTED,
    }
}

fn paint_row(ui: &Ui, rect: Rect, fill: Color32, cells: [(&str, Color32); 5]) {
    ui.painter().rect_filled(rect, 0.0, fill);
    let widths = [103.0, 144.0, (rect.width() - 405.0).max(0.0), 80.0, 78.0];
    let mut x = rect.left();
    for ((value, color), width) in cells.into_iter().zip(widths) {
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
        let clip = cell.intersect(rect).shrink2(vec2(5.0, 0.0));
        if clip.is_positive() {
            ui.painter().with_clip_rect(clip).text(
                pos2(clip.left(), clip.center().y),
                Align2::LEFT_CENTER,
                value,
                FontId::proportional(12.0),
                color,
            );
        }
        x += width;
    }
}
