//! Native egui presentation. All event operations use the application service.

mod clock;
mod details;
mod export;
mod icons;
mod indexes;
mod live;
mod options;
mod shortcuts;
mod sidebar;
mod summary;
mod table;
mod text;
mod theme;
mod toolbar;
mod tree;

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, mpsc::TryRecvError},
    time::{Duration, Instant},
};

use eframe::egui::{self, Frame, Modifiers};
use rustyevents::{
    analysis::Analysis,
    domain::{ErrorKind, EventDetail, EventFilter, EventSummary, EventTime, TraceError},
    eventlog::{self, PRIMARY_CHANNELS},
    indexer::IndexConfig,
    paging::{PagePosition, PageRequest},
    service::{Catalog, ChannelInfo, EventService, OpenedFile, PageUpdate, Request, TaskName},
};

use clock::Clock;
use details::{DetailTab, Field};
use export::Export;
pub(crate) use icons::window as window_icon;
use indexes::IndexPanel;
use live::Live;
pub(crate) use options::Preferences;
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
/// Providers whose task categories are remembered.
const MAX_TASK_PROVIDERS: usize = 4096;

enum PageState {
    Loading,
    Ready,
    Cancelled,
    Failed(TraceError),
}

/// Channels and files that the user wants to see together.
#[derive(Clone, Debug, PartialEq)]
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

pub(super) struct RustyEvents {
    /// Process start, until the first events are painted.
    started: Option<Instant>,
    service: EventService,
    catalog_job: Option<Request<Catalog>>,
    catalog: Catalog,
    catalog_error: Option<TraceError>,
    sidebar: Sidebar,
    indexes: IndexPanel,
    /// Files opened in this session.
    files: Vec<OpenedFile>,
    files_job: Option<Request<Vec<OpenedFile>>>,
    export: Export,
    preferences: Preferences,
    preferences_path: PathBuf,
    clock: Clock,
    /// Width of the buttons next to the search in the last frame.
    toolbar_width: f32,

    scope: Scope,
    inputs: FilterInputs,
    filters_open: bool,
    /// The search takes the focus in the next frame.
    focus_search: bool,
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
    /// Rows chosen for an export, by source and record.
    marked: HashSet<(Arc<str>, u64)>,
    /// Row where a range of marks starts.
    anchor: Option<EventSummary>,
    detail_job: Option<Request<EventDetail>>,
    detail: Option<Result<EventDetail, TraceError>>,
    /// Values of the XML of the detail.
    fields: Vec<Field>,
    tab: DetailTab,
    /// Names of the task categories, by provider and number.
    tasks: HashMap<Box<str>, HashMap<u16, Option<String>>>,
    tasks_job: Option<Request<Vec<TaskName>>>,
}

impl RustyEvents {
    pub(super) fn new(
        cc: &eframe::CreationContext<'_>,
        started: Instant,
        config: IndexConfig,
        preferences: Preferences,
    ) -> Result<Self, TraceError> {
        let ctx = cc.egui_ctx.clone();
        theme::install(&ctx);
        theme::choose(&ctx, preferences.theme);
        ctx.set_zoom_factor(preferences.zoom);
        preferences.apply_language();
        let preferences_path = Preferences::path(&config);
        let service = EventService::new(config, move || ctx.request_repaint())?;
        let scope = preferences
            .scope
            .clone()
            .unwrap_or_else(|| Scope::Channels(vec![PRIMARY_CHANNELS[0].into()]));
        let clock = Clock::new(preferences.utc);
        let mut app = Self {
            started: Some(started),
            catalog_job: None,
            // These can be opened even if the catalog fails or takes a while.
            catalog: Catalog {
                channels: PRIMARY_CHANNELS.map(ChannelInfo::unknown).into(),
                complete: false,
            },
            catalog_error: None,
            sidebar: Sidebar::new(
                preferences.show_direct,
                preferences.hide_empty,
                preferences.expanded.clone(),
            ),
            indexes: IndexPanel::default(),
            files: Vec::new(),
            files_job: None,
            export: Export::default(),
            preferences,
            preferences_path,
            clock,
            toolbar_width: 460.0,
            scope,
            inputs: FilterInputs::default(),
            filters_open: false,
            focus_search: false,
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
            marked: HashSet::new(),
            anchor: None,
            detail_job: None,
            detail: None,
            fields: Vec::new(),
            tab: DetailTab::General,
            tasks: HashMap::new(),
            tasks_job: None,
            service,
        };
        app.build_tree();
        app.run();
        app.catalog_job = Some(app.service.channels());
        Ok(app)
    }

    fn scope_all(&self) -> impl Iterator<Item = &Arc<str>> {
        self.catalog
            .channels
            .iter()
            .filter(|channel| channel.records().is_some_and(|records| records > 0))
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
            Scope::All => text::global_title(self.request.channels().count()).into(),
            Scope::Channels(channels) if channels.len() == 1 => {
                text::source_title(&channels[0]).into()
            }
            Scope::Channels(channels) => {
                text::source_count(channels.len(), !channels.iter().all(is_channel)).into()
            }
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
        match self.inputs.parse(&self.clock) {
            Ok(filter) => {
                self.invalid_input = None;
                self.request = PageRequest::first(self.scope_channels(), filter);
                self.previous.clear();
                self.failures.clear();
                self.analysis_job = None;
                self.analysis = None;
                self.update_summary();
                if self.scope == Scope::All && !self.catalog.complete {
                    // The channels are not known yet. The query starts when they are.
                    self.reset_page();
                    return;
                }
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
        self.marked.clear();
        self.anchor = None;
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

    fn coverage(&self) -> rustyevents::indexer::IndexCoverage {
        self.service
            .index_coverage(self.searched_channels().map(|channel| &**channel))
    }

    /// Channels of the query, without the files, whose search needs no index.
    fn searched_channels(&self) -> impl Iterator<Item = &Arc<str>> {
        self.request
            .channels()
            .filter(|channel| is_channel(channel))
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

    /// Adopts the zone of the options, or a new one of Windows, without changing any query.
    fn update_clock(&mut self) {
        let clock = Clock::new(self.preferences.utc);
        if clock.has_zone_of(&self.clock) {
            return;
        }
        let views = self.views.iter_mut().map(|view| &mut view.inputs);
        for inputs in views.chain([&mut self.inputs]) {
            inputs.translate(&self.clock, &clock);
        }
        self.clock = clock;
    }

    fn refresh(&mut self) {
        self.update_clock();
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
        let edge = |ticks| {
            EventTime::from_filetime(ticks).map_or(String::new(), |time| self.clock.input(time))
        };
        let (from, until) = (
            edge(ticks.saturating_sub(margin)),
            edge(ticks.saturating_add(margin)),
        );
        self.push_view();
        // The events of a file can come from another computer.
        self.scope = if is_channel(&event.channel) {
            Scope::All
        } else {
            Scope::Channels(self.files.iter().map(|file| file.path.clone()).collect())
        };
        self.grouped = false;
        self.inputs = FilterInputs {
            from,
            until,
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

    fn is_marked(&self, event: &EventSummary) -> bool {
        // Most frames have no marks, and a key needs a reference to the channel.
        !self.marked.is_empty()
            && self
                .marked
                .contains(&(event.channel.clone(), event.record_id))
    }

    /// Selects a row, adds it to the marked ones, or marks all from the last one selected.
    fn choose(&mut self, index: usize, modifiers: Modifiers) {
        let key = |event: &EventSummary| (event.channel.clone(), event.record_id);
        let event = self.rows[index].clone();
        let anchor = self
            .anchor
            .as_ref()
            .and_then(|anchor| self.rows.iter().position(|row| row == anchor));
        if let Some(anchor) = anchor.filter(|_| modifiers.shift) {
            let range = anchor.min(index)..=anchor.max(index);
            self.marked = self.rows.range(range).map(key).collect();
        } else {
            if modifiers.command {
                if self.marked.is_empty() {
                    self.marked.extend(self.selected.as_ref().map(key));
                }
                if !self.marked.remove(&key(&event)) {
                    self.marked.insert(key(&event));
                }
            } else {
                self.marked.clear();
            }
            self.anchor = Some(event.clone());
        }
        self.select(event);
    }

    /// Shows the files that the user has opened.
    fn poll_files(&mut self) {
        let Some(result) = poll_once(self.files_job.as_ref()) else {
            return;
        };
        self.files_job = None;
        let Ok(opened) = result else {
            return;
        };
        let mut scope = Vec::new();
        for file in opened {
            if file.records.is_ok() {
                scope.push(file.path.clone());
            }
            // Opening a file again updates its number of events.
            self.files.retain(|known| known.path != file.path);
            self.files.push(file);
        }
        self.sidebar
            .expanded
            .insert(sidebar::Section::Files.key().into());
        self.list_tree();
        if !scope.is_empty() {
            self.push_view();
            self.set_scope(Scope::Channels(scope));
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_catalog();
        self.poll_titles();
        self.poll_tasks();
        self.poll_files();
        self.poll_export();
        if let Some(result) = poll_once(self.detail_job.as_ref()) {
            self.fields = match &result {
                Ok(EventDetail { xml: Ok(xml), .. }) => details::fields(xml),
                _ => Vec::new(),
            };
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
            || self.export.is_running()
            || self.files_job.is_some()
            || self.tasks_job.is_some()
            || self.is_waiting_for_titles()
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
                    let first = catalog.complete && !self.catalog.complete;
                    self.catalog = catalog;
                    self.build_tree();
                    if first && self.scope == Scope::All {
                        self.run();
                    }
                }
            }
            Err(error) => {
                self.catalog_error = Some(error);
                if self.scope == Scope::All && !self.catalog.complete {
                    self.page_state = PageState::Failed(error);
                }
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
                        self.summarize();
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

impl eframe::App for RustyEvents {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(seconds) = frame.info().cpu_usage
            && seconds > SLOW_FRAME_SECONDS
        {
            tracing::debug!(milliseconds = seconds * 1000.0, "slow frame");
        }
        self.poll(ctx);
        self.track_window(ctx);
        if !self.rows.is_empty()
            && let Some(started) = self.started.take()
        {
            tracing::debug!(
                elapsed_ms = started.elapsed().as_millis(),
                "first events ready to paint"
            );
        }
        theme::follow(ctx);
        // The user can come back from changing the time zone of Windows.
        if ctx.input(|input| input.events.contains(&egui::Event::WindowFocused(true))) {
            self.update_clock();
        }
        self.shortcuts(ctx);
        self.title_bar(ctx);
        self.channels_panel(ctx);
        self.index_panel(ctx);
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::base())
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                let details = egui::TopBottomPanel::bottom("details")
                    .min_height(80.0)
                    .max_height((ui.available_height() * 0.7).max(80.0))
                    .default_height(self.preferences.details)
                    .resizable(true)
                    .frame(
                        Frame::new()
                            .fill(theme::panel())
                            .inner_margin(egui::Margin::symmetric(10, 8)),
                    )
                    .show_inside(ui, |ui| self.details(ui));
                self.preferences.details = details.response.rect.height();
                self.header(ui);
                self.summary_strip(ui);
                if self.grouped {
                    self.group_table(ui);
                } else {
                    self.table(ui);
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_preferences();
    }
}

/// Reports whether a source is a channel of this computer and not a file.
fn is_channel(source: &Arc<str>) -> bool {
    !eventlog::is_file(source)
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
