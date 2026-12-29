//! Native egui presentation. All event operations use the application service.

mod details;
mod indexes;
mod live;
mod sidebar;
mod summary;
mod table;
mod text;
mod theme;
mod toolbar;

use std::{
    borrow::Cow,
    collections::VecDeque,
    sync::{Arc, mpsc::TryRecvError},
    time::{Duration, Instant},
};

use eframe::egui::{self, Frame, Key, Modifiers};
use wintrace::{
    analysis::Analysis,
    domain::{ErrorKind, EventDetail, EventFilter, EventSummary, EventTime, TraceError},
    eventlog::PRIMARY_CHANNELS,
    indexer::IndexConfig,
    paging::{PagePosition, PageRequest},
    service::{Catalog, EventService, PageUpdate, Request},
};

use details::DetailTab;
use indexes::IndexPanel;
use live::Live;
use sidebar::Sidebar;
use summary::Summary;
use toolbar::FilterInputs;

/// Pause after the last keystroke before a search starts.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
const SLOW_FRAME_SECONDS: f32 = 0.016;
/// Windows offered to look for events around another one.
const NEARBY_MINUTES: [u64; 3] = [1, 5, 30];
/// Previous views kept for the back button.
const MAX_VIEWS: usize = 32;

enum PageState {
    Loading,
    Ready,
    Cancelled,
    Failed(TraceError),
}

/// Channels that the user wants to see together.
#[derive(Clone, PartialEq)]
enum Scope {
    /// Every channel that holds events and can be read.
    All,
    Channels(Vec<Arc<str>>),
}

/// A query that the back button restores.
struct View {
    scope: Scope,
    inputs: FilterInputs,
    grouped: bool,
    selected: Option<EventSummary>,
}

pub(super) struct WinTrace {
    /// Process start, until the first events are painted.
    started: Option<Instant>,
    service: EventService,
    catalog_job: Option<Request<Catalog>>,
    catalog: Catalog,
    catalog_error: Option<TraceError>,
    sidebar: Sidebar,
    indexes: IndexPanel,

    scope: Scope,
    inputs: FilterInputs,
    filters_open: bool,
    invalid_input: Option<&'static str>,
    search_edited: Option<Instant>,
    /// The visible search ran while some of its indexes were being updated.
    awaiting_index: bool,
    views: Vec<View>,

    request: PageRequest,
    page_job: Option<Request<PageUpdate>>,
    page_state: PageState,
    rows: VecDeque<EventSummary>,
    failures: Vec<(Arc<str>, TraceError)>,
    /// Start of the visible page and of the newer ones that lead to it.
    start: Option<PagePosition>,
    previous: Vec<PagePosition>,
    older: Option<PagePosition>,

    analysis_job: Option<Request<Analysis>>,
    analysis: Option<Analysis>,
    summary: Summary,
    /// The table shows one row per repeated event.
    grouped: bool,
    live: Option<Live>,

    scroll_revision: u64,
    scroll_offset: f32,
    scroll_to: Option<f32>,
    viewport_height: f32,
    /// Event to select and show once its page is ready.
    pending_selection: Option<EventSummary>,
    selected: Option<EventSummary>,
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
        theme::apply(&ctx);
        let service = EventService::new(IndexConfig::from_env(), move || ctx.request_repaint())?;
        let scope = Scope::Channels(vec![PRIMARY_CHANNELS[0].into()]);
        let mut app = Self {
            started: Some(started),
            catalog_job: None,
            catalog: Catalog::default(),
            catalog_error: None,
            sidebar: Sidebar::default(),
            indexes: IndexPanel::default(),
            scope,
            inputs: FilterInputs::default(),
            filters_open: false,
            invalid_input: None,
            search_edited: None,
            awaiting_index: false,
            views: Vec::new(),
            request: PageRequest::first([PRIMARY_CHANNELS[0]], EventFilter::default()),
            page_job: None,
            page_state: PageState::Loading,
            rows: VecDeque::new(),
            failures: Vec::new(),
            start: None,
            previous: Vec::new(),
            older: None,
            analysis_job: None,
            analysis: None,
            summary: Summary::default(),
            grouped: false,
            live: None,
            scroll_revision: 0,
            scroll_offset: 0.0,
            scroll_to: None,
            viewport_height: 0.0,
            pending_selection: None,
            selected: None,
            detail_job: None,
            detail: None,
            tab: DetailTab::Message,
            service,
        };
        app.run();
        app.catalog_job = Some(app.service.channels());
        Ok(app)
    }

    fn scope_all(&self) -> impl Iterator<Item = &Arc<str>> {
        self.catalog
            .channels
            .iter()
            .filter(|channel| channel.records.is_some_and(|records| records > 0))
            .map(|channel| &channel.name)
    }

    fn scope_channels(&self) -> Vec<Arc<str>> {
        match &self.scope {
            Scope::All => self.scope_all().cloned().collect(),
            Scope::Channels(channels) => channels.clone(),
        }
    }

    fn scope_title(&self) -> Cow<'static, str> {
        match &self.scope {
            Scope::All => text::all_channels(self.request.channels().count()).into(),
            Scope::Channels(channels) if channels.len() == 1 => channels[0].to_string().into(),
            Scope::Channels(channels) => text::channel_count(channels.len()).into(),
        }
    }

    fn scope_names(&self) -> String {
        const SHOWN: usize = 15;
        let mut names: Vec<_> = self
            .request
            .channels()
            .take(SHOWN)
            .map(|name| &**name)
            .collect();
        if self.request.channels().count() > SHOWN {
            names.push("…");
        }
        names.join("\n")
    }

    fn set_scope(&mut self, scope: Scope) {
        if self.scope != scope {
            self.scope = scope;
            self.run();
        }
    }

    fn apply_filters(&mut self) {
        self.search_edited = None;
        self.run();
    }

    /// Starts the query that the scope and the filters describe.
    fn run(&mut self) {
        match self.inputs.parse() {
            Ok(filter) => {
                self.invalid_input = None;
                self.request = PageRequest::first(self.scope_channels(), filter);
                self.previous.clear();
                self.failures.clear();
                self.analysis_job = None;
                self.analysis = None;
                self.update_summary();
                if self.live.is_some() {
                    self.start_live();
                } else {
                    self.load(self.request.clone());
                }
            }
            Err(message) => {
                self.invalid_input = Some(message);
                self.filters_open = true;
            }
        }
    }

    fn stop_reading(&mut self) {
        self.page_job = None;
        self.analysis_job = None;
    }

    fn reset_page(&mut self) {
        // Dropping the old jobs cancels them before the new one is queued.
        self.page_job = None;
        self.detail_job = None;
        self.detail = None;
        self.selected = None;
        self.rows.clear();
        self.start = None;
        self.older = None;
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        self.scroll_offset = 0.0;
        self.scroll_to = None;
        self.page_state = PageState::Loading;
    }

    fn load(&mut self, request: PageRequest) {
        self.reset_page();
        self.awaiting_index = request.filter().text.is_some() && self.coverage().syncing > 0;
        self.page_job = Some(self.service.page(request));
    }

    fn coverage(&self) -> wintrace::indexer::IndexCoverage {
        self.service
            .index_coverage(self.request.channels().map(|channel| &**channel))
    }

    fn go_older(&mut self, position: &PagePosition) {
        self.previous.extend(self.start.take());
        self.load(self.request.resume(position));
    }

    fn go_newer(&mut self) {
        if let Some(position) = self.previous.pop() {
            self.load(self.request.resume(&position));
        }
    }

    fn refresh(&mut self) {
        self.service.sync_indexes();
        self.catalog_job = Some(self.service.channels());
        self.run();
    }

    /// Remembers the current view so that a drill-down can be undone.
    fn push_view(&mut self) {
        // The new view looks at the past.
        self.live = None;
        if self.views.len() == MAX_VIEWS {
            self.views.remove(0);
        }
        self.views.push(View {
            scope: self.scope.clone(),
            inputs: self.inputs.clone(),
            grouped: self.grouped,
            selected: self.selected.clone(),
        });
    }

    fn go_back(&mut self) {
        let Some(view) = self.views.pop() else {
            return;
        };
        self.scope = view.scope;
        self.inputs = view.inputs;
        self.grouped = view.grouped;
        self.pending_selection = view.selected;
        self.run();
    }

    /// Shows the events of every channel around the time of another one.
    fn show_nearby(&mut self, event: EventSummary, minutes: u64) {
        const TICKS_PER_MINUTE: u64 = 60 * 10_000_000;
        let Some(ticks) = event.time.map(EventTime::filetime) else {
            return;
        };
        let margin = minutes * TICKS_PER_MINUTE;
        let edge =
            |ticks| EventTime::from_filetime(ticks).map_or(String::new(), |time| time.to_string());
        self.push_view();
        self.scope = Scope::All;
        self.grouped = false;
        self.inputs = FilterInputs {
            from: edge(ticks.saturating_sub(margin)),
            until: edge(ticks.saturating_add(margin)),
            ..Default::default()
        };
        self.filters_open = true;
        self.pending_selection = Some(event);
        self.run();
    }

    fn select(&mut self, event: EventSummary) {
        if self.selected.as_ref() == Some(&event) {
            return;
        }
        self.detail = None;
        // The old request is cancelled before the new one is queued.
        self.detail_job = None;
        self.detail_job = Some(self.service.detail(event.clone()));
        self.selected = Some(event);
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_catalog();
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
        if self.awaiting_index {
            self.follow_indexes();
        }
        self.poll_page();
        self.poll_live(ctx);
        self.poll_analysis();
        if self.page_job.is_some()
            || self.analysis_job.is_some()
            || self.detail_job.is_some()
            || self.catalog_job.is_some()
        {
            // Also detects an unexpectedly disconnected worker with no output to wake the UI.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn poll_catalog(&mut self) {
        let Some(result) = poll_once(self.catalog_job.as_ref()) else {
            return;
        };
        match result {
            Ok(catalog) => {
                self.catalog_error = None;
                if catalog.complete {
                    self.catalog_job = None;
                }
                // While refreshing, the previous counts stay until the new ones arrive.
                if catalog.complete || !self.catalog.complete {
                    self.catalog = catalog;
                    self.filter_catalog();
                }
            }
            Err(error) => {
                self.catalog_error = Some(error);
                self.catalog_job = None;
            }
        }
    }

    /// Repeats a search when its indexes have more to offer.
    fn follow_indexes(&mut self) {
        let coverage = self.coverage();
        let refresh = match self.page_state {
            PageState::Failed(error) if error.kind == ErrorKind::NotIndexed => {
                coverage.searchable > 0
            }
            PageState::Ready => coverage.syncing == 0,
            _ => false,
        };
        // Repeating returns to the first page, so it must not interrupt the reader.
        if refresh && self.selected.is_none() && self.previous.is_empty() {
            self.run();
        }
    }

    fn poll_page(&mut self) {
        for _ in 0..4 {
            match poll_once(self.page_job.as_ref()) {
                Some(Ok(PageUpdate::Batch(batch))) => self.rows.extend(batch),
                Some(Ok(PageUpdate::Finished(edges))) => {
                    self.page_job = None;
                    self.page_state = PageState::Ready;
                    self.start = edges.start;
                    self.older = edges.older;
                    if self.previous.is_empty() {
                        self.failures = edges.failures;
                        // The first page does not compete with the count.
                        self.analyse();
                    } else {
                        self.failures.extend(edges.failures);
                    }
                    self.restore_selection();
                }
                Some(Err(error)) => {
                    self.page_state = PageState::Failed(error);
                    self.page_job = None;
                }
                None => break,
            }
        }
    }

    fn restore_selection(&mut self) {
        let Some(event) = self.pending_selection.take() else {
            return;
        };
        if let Some(index) = self.rows.iter().position(|row| *row == event) {
            self.select(event);
            let top = index as f32 * theme::ROW_HEIGHT;
            let center = top - (self.viewport_height - theme::ROW_HEIGHT) / 2.0;
            self.scroll_to = Some(center.max(0.0));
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
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F5)) {
            self.refresh();
        }
        self.title_bar(ctx);
        self.channels_panel(ctx);
        self.index_panel(ctx);
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BASE)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("details")
                    .min_height(40.0)
                    .max_height((ui.available_height() * 0.6).max(40.0))
                    .default_height(150.0)
                    .resizable(true)
                    .frame(
                        Frame::new()
                            .fill(theme::PANEL)
                            .inner_margin(egui::Margin::same(8)),
                    )
                    .show_inside(ui, |ui| self.details(ui));
                self.header(ui);
                self.summary_strip(ui);
                if self.grouped {
                    self.group_table(ui);
                } else {
                    self.table(ui);
                }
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
