//! Navigation tree: Windows logs, application logs, files and global search.

use std::{collections::HashSet, sync::Arc};

use eframe::egui::{
    self, Align2, EventFilter, FontId, Frame, Id, Key, Modifiers, Rect, Response, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use rustyevents::{
    domain::{ChannelKind, ErrorKind},
    eventlog::PRIMARY_CHANNELS,
    indexer::IndexState,
    platform::Dialog,
    service::{ChannelInfo, ProviderTitle, Request},
};

use super::{
    RustyEvents, Scope,
    icons::{self, Icon},
    options::outlined,
    poll_once, text, theme,
    tree::{self, Line, Titles, Tree, View},
};

const INDENT: f32 = 14.0;

/// Root folders, whose keys cannot be the name of a provider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Section {
    Windows,
    Applications,
    Files,
}

impl Section {
    pub(super) const ALL: [Self; 3] = [Self::Windows, Self::Applications, Self::Files];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Windows => "\\windows",
            Self::Applications => "\\applications",
            Self::Files => "\\files",
        }
    }

    fn look(self) -> (&'static str, Icon) {
        match self {
            Self::Windows => (text::windows_logs(), Icon::Windows),
            Self::Applications => (text::application_logs(), Icon::Apps),
            Self::Files => (text::evtx_files(), Icon::Archive),
        }
    }
}

/// What a row of the tree stands for.
#[derive(Clone, Debug)]
enum Item {
    Everything,
    /// A section or a folder, by its key.
    Folder {
        key: String,
        icon: Icon,
        open: bool,
    },
    /// Position in the catalog.
    Log(usize),
    /// Position in the list of opened files.
    File(usize),
    OpenFile,
}

struct Row {
    depth: usize,
    label: String,
    item: Item,
    /// Does not change while the row moves, so the focus follows it.
    id: Id,
}

pub(super) struct Sidebar {
    search: String,
    pub(super) focus_search: bool,
    pub(super) show_direct: bool,
    pub(super) hide_empty: bool,
    /// Check boxes are visible and a click adds to the selection.
    multiple: bool,
    /// Keys of the open sections and folders.
    pub(super) expanded: HashSet<String>,
    tree: Tree,
    titles: Titles,
    titles_job: Option<Request<Vec<ProviderTitle>>>,
    /// Visible part of the tree, recalculated only when something changes.
    rows: Vec<Row>,
    hidden: usize,
    offset: f32,
    height: f32,
    scroll_to: Option<f32>,
}

impl Sidebar {
    pub(super) fn new(show_direct: bool, hide_empty: bool, expanded: HashSet<String>) -> Self {
        Self {
            search: String::new(),
            focus_search: false,
            show_direct,
            hide_empty,
            multiple: false,
            expanded,
            tree: Tree::default(),
            titles: Titles::new(),
            titles_job: None,
            rows: Vec::new(),
            hidden: 0,
            offset: 0.0,
            height: 0.0,
            scroll_to: None,
        }
    }

    /// Words of the search. The separators of a path only divide it.
    fn terms(&self) -> Vec<String> {
        text::fold(&self.search)
            .split(|letter: char| letter.is_whitespace() || "\\/>›".contains(letter))
            .filter(|term| !term.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Discards the names in the previous language.
    pub(super) fn forget_titles(&mut self) {
        self.titles.clear();
        self.titles_job = None;
    }
}

enum Choice {
    Only(Arc<str>),
    Toggle(Arc<str>),
    Everything,
    Fold(String, bool),
    FoldAll(String, bool),
    OpenFiles,
    CloseFile(Arc<str>),
    Index(Arc<str>),
}

impl RustyEvents {
    /// Places every channel of the catalog in its folder.
    pub(super) fn build_tree(&mut self) {
        self.sidebar.tree = Tree::new(&self.catalog.channels, &self.sidebar.titles);
        self.list_tree();
    }

    /// Obtains the rows that the open folders, the search and the options leave visible.
    pub(super) fn list_tree(&mut self) {
        let sidebar = &self.sidebar;
        let terms = sidebar.terms();
        let searching = !terms.is_empty();
        let channels = &self.catalog.channels;
        let listed: Vec<bool> = channels
            .iter()
            .map(|channel| {
                (sidebar.show_direct || !channel.is_direct())
                    && !(sidebar.hide_empty && channel.records() == Some(0))
            })
            .collect();
        // A search finds any log by its name or its path, even if the options hide it.
        let found: HashSet<usize> = if searching {
            let mut paths: Vec<String> = Vec::new();
            let mut found = HashSet::new();
            let everything = View {
                keep: &|_| true,
                expanded: &sidebar.expanded,
                open_all: true,
            };
            for (section, nodes) in [
                (Section::Windows, &sidebar.tree.windows),
                (Section::Applications, &sidebar.tree.applications),
            ] {
                tree::walk(nodes, 0, &everything, &mut |depth, line| {
                    paths.truncate(depth);
                    match line {
                        Line::Folder { folder, .. } => paths.push(text::fold(&folder.label)),
                        Line::Log(leaf) => {
                            let channel = &channels[leaf.channel];
                            let names = [
                                section.look().0,
                                &leaf.label,
                                &channel.name,
                                &channel.publisher,
                            ];
                            let names = text::fold(&names.join("\n"));
                            if terms.iter().all(|term| {
                                names.contains(term) || paths.iter().any(|path| path.contains(term))
                            }) {
                                found.insert(leaf.channel);
                            }
                        }
                    }
                });
            }
            found
        } else {
            HashSet::new()
        };
        let keep = |channel: usize| {
            if searching {
                found.contains(&channel)
            } else {
                listed[channel]
            }
        };
        let view = View {
            keep: &keep,
            expanded: &sidebar.expanded,
            open_all: searching,
        };
        let mut rows = Vec::new();
        let mut add = |depth, label: String, item: Item| {
            let id = match &item {
                Item::Everything => Id::new("tree everything"),
                Item::Folder { key, .. } => Id::new(("tree folder", key)),
                Item::Log(index) => Id::new(("tree log", &channels[*index].name)),
                Item::File(index) => Id::new(("tree file", &self.files[*index].path)),
                Item::OpenFile => Id::new("tree open file"),
            };
            rows.push(Row {
                depth,
                label,
                item,
                id,
            });
        };
        if !searching {
            add(0, text::global_search().into(), Item::Everything);
        }
        for section in Section::ALL {
            let nodes = match section {
                Section::Windows => &sidebar.tree.windows,
                Section::Applications => &sidebar.tree.applications,
                Section::Files => &Vec::new(),
            };
            let files: Vec<usize> = (0..self.files.len())
                .filter(|index| {
                    let path = text::fold(&self.files[*index].path);
                    section == Section::Files && terms.iter().all(|term| path.contains(term))
                })
                .collect();
            let mut lines = Vec::new();
            tree::walk(nodes, 1, &view, &mut |depth, line| {
                lines.push((depth, line))
            });
            if searching && lines.is_empty() && files.is_empty() {
                continue;
            }
            let open = searching || sidebar.expanded.contains(section.key());
            let (label, icon) = section.look();
            let key = section.key().to_owned();
            add(0, label.into(), Item::Folder { key, icon, open });
            if !open {
                continue;
            }
            for (depth, line) in lines {
                match line {
                    Line::Folder { folder, open } => {
                        let (key, icon) = (folder.key.clone(), Icon::Folder);
                        add(
                            depth,
                            folder.label.clone(),
                            Item::Folder { key, icon, open },
                        );
                    }
                    Line::Log(leaf) => add(depth, leaf.label.clone(), Item::Log(leaf.channel)),
                }
            }
            for index in files {
                let name = text::short_name(&self.files[index].path);
                add(1, name.into(), Item::File(index));
            }
            if section == Section::Files && !searching {
                add(1, text::open_files().into(), Item::OpenFile);
            }
        }
        self.sidebar.hidden = listed.iter().filter(|listed| !**listed).count();
        self.sidebar.rows = rows;
        self.request_titles(searching);
    }

    /// Asks for the titles of the providers once some of their folders can be visible.
    fn request_titles(&mut self, searching: bool) {
        let sidebar = &mut self.sidebar;
        let is_open = |section: Section| sidebar.expanded.contains(section.key());
        let folders = sidebar.expanded.iter().any(|key| !key.starts_with('\\'));
        if sidebar.titles_job.is_some() || !(searching || is_open(Section::Applications)) {
            return;
        }
        let mut wanted: Vec<_> = self
            .catalog
            .channels
            .iter()
            .filter(|channel| searching || sidebar.show_direct || !channel.is_direct())
            .map(|channel| &channel.publisher)
            .filter(|publisher| {
                // The name of the others already tells their first folder.
                (searching || folders || publisher.matches('-').count() < 2)
                    && !publisher.is_empty()
                    && !sidebar.titles.contains_key(*publisher)
            })
            .cloned()
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        if !wanted.is_empty() {
            let language = self.preferences.language_id();
            sidebar.titles_job = Some(self.service.publisher_titles(wanted, language));
        }
    }

    pub(super) fn poll_titles(&mut self) {
        let Some(result) = poll_once(self.sidebar.titles_job.as_ref()) else {
            return;
        };
        self.sidebar.titles_job = None;
        if let Ok(titles) = result {
            self.sidebar.titles.extend(titles);
            self.build_tree();
        }
    }

    pub(super) fn is_waiting_for_titles(&self) -> bool {
        self.sidebar.titles_job.is_some()
    }

    pub(super) fn channels_panel(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let panel = egui::SidePanel::left("channels")
            .default_width(self.preferences.sidebar)
            .width_range(super::options::SIDEBAR_WIDTH)
            .frame(
                Frame::new()
                    .fill(theme::panel())
                    .inner_margin(egui::Margin::symmetric(8, 8)),
            )
            .show(ctx, |ui| {
                self.tree_header(ui);
                self.tree_footer(ui);
                if let Some(error) = self.catalog_error {
                    ui.colored_label(theme::error(), text::error(error));
                } else if self.sidebar.rows.is_empty() {
                    ui.colored_label(theme::muted(), text::empty_catalog());
                }
                self.move_focus(ui.ctx(), &mut choice);
                let mut area = ScrollArea::vertical()
                    .id_salt("tree")
                    .auto_shrink([false, false]);
                if let Some(offset) = self.sidebar.scroll_to.take() {
                    area = area.vertical_scroll_offset(offset);
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                let output = area.show_rows(
                    ui,
                    theme::ROW_HEIGHT,
                    self.sidebar.rows.len(),
                    |ui, range| {
                        for index in range {
                            self.tree_row(ui, &self.sidebar.rows[index], &mut choice);
                        }
                    },
                );
                self.sidebar.offset = output.state.offset.y;
                self.sidebar.height = output.inner_rect.height();
            });
        self.preferences.sidebar = panel.response.rect.width();
        if let Some(choice) = choice {
            self.apply_choice(choice);
        }
    }

    /// Search and options over the tree.
    fn tree_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let options = icons::button(ui, Icon::Options, text::tree_options(), true, false)
                    .on_hover_text(text::tree_options());
                egui::Popup::menu(&options)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| self.tree_options(ui));
                let multiple = self.sidebar.multiple;
                if icons::button(ui, Icon::Checked, text::multiple(), true, multiple)
                    .on_hover_text(format!("{}\n{}", text::multiple(), text::multiple_hint()))
                    .clicked()
                {
                    self.sidebar.multiple = !multiple;
                }
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.sidebar.search)
                        .hint_text(theme::hint_text(text::channel_search()))
                        .margin(egui::Margin::symmetric(6, 4))
                        .desired_width(f32::INFINITY),
                );
                search.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::TextEdit, true, text::channel_search())
                });
                if std::mem::take(&mut self.sidebar.focus_search) {
                    search.request_focus();
                }
                // Escape leaves the field, and the whole tree has to be back.
                let cancelled =
                    search.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape));
                if cancelled {
                    self.sidebar.search.clear();
                }
                if search.changed() || cancelled {
                    self.list_tree();
                    self.sidebar.scroll_to = Some(0.0);
                }
            });
        });
        ui.add_space(6.0);
        if self.sidebar.multiple
            && let Scope::Channels(channels) = &self.scope
        {
            let files = !channels.iter().all(super::is_channel);
            let count = text::source_count(channels.len(), files);
            ui.colored_label(theme::accent(), format!("{}: {count}", text::multiple()));
            ui.add_space(4.0);
        }
    }

    pub(super) fn tree_options(&mut self, ui: &mut Ui) {
        ui.colored_label(theme::muted(), text::tree_options());
        let direct = outlined(ui, |ui| {
            ui.checkbox(&mut self.sidebar.show_direct, text::show_direct())
        });
        let mut show_empty = !self.sidebar.hide_empty;
        let empty = outlined(ui, |ui| ui.checkbox(&mut show_empty, text::show_empty()));
        self.sidebar.hide_empty = !show_empty;
        if direct.changed() || empty.changed() {
            self.list_tree();
            self.save_preferences();
        }
        ui.separator();
        for (label, open) in [(text::expand_all(), true), (text::collapse_all(), false)] {
            if ui.button(label).clicked() {
                for section in Section::ALL {
                    self.fold_all(section.key(), open);
                }
                self.list_tree();
                ui.close();
            }
        }
    }

    /// Size of the catalog, so that nothing is hidden without notice.
    fn tree_footer(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("tree footer")
            .frame(Frame::new().inner_margin(egui::Margin {
                top: 6,
                ..Default::default()
            }))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.catalog_job.is_some() && !self.catalog.complete {
                        ui.spinner();
                        ui.colored_label(theme::muted(), text::loading_channels());
                        return;
                    }
                    let total = self.catalog.channels.len();
                    let summary = text::catalog_total(total, self.sidebar.hidden);
                    let summary = RichText::new(summary).size(11.5).color(theme::muted());
                    ui.add(egui::Label::new(summary).truncate());
                    if self.sidebar.hidden > 0 && ui.small_button(text::show_hidden()).clicked() {
                        self.sidebar.show_direct = true;
                        self.sidebar.hide_empty = false;
                        self.list_tree();
                        self.save_preferences();
                    }
                });
            });
    }

    /// Handles the keys of a tree while one of its rows has the focus.
    fn move_focus(&mut self, ctx: &egui::Context, choice: &mut Option<Choice>) {
        let Some(focused) = ctx.memory(|memory| memory.focused()) else {
            return;
        };
        let rows = &self.sidebar.rows;
        let Some(current) = rows.iter().position(|row| row.id == focused) else {
            return;
        };
        ctx.memory_mut(|memory| {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(focused, filter);
        });
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let page = (self.sidebar.height / theme::ROW_HEIGHT) as usize;
        let last = rows.len() - 1;
        let parent = || {
            let depth = rows[current].depth;
            rows[..current].iter().rposition(|row| row.depth < depth)
        };
        let folder = match &rows[current].item {
            Item::Folder { key, open, .. } => Some((key, *open)),
            _ => None,
        };
        let target = if pressed(Key::ArrowDown) {
            Some((current + 1).min(last))
        } else if pressed(Key::ArrowUp) {
            Some(current.saturating_sub(1))
        } else if pressed(Key::PageDown) {
            Some((current + page).min(last))
        } else if pressed(Key::PageUp) {
            Some(current.saturating_sub(page))
        } else if pressed(Key::Home) {
            Some(0)
        } else if pressed(Key::End) {
            Some(last)
        } else if pressed(Key::ArrowRight) {
            match folder {
                Some((key, false)) => {
                    *choice = Some(Choice::Fold(key.clone(), true));
                    None
                }
                Some((_, true)) => Some((current + 1).min(last)),
                None => None,
            }
        } else if pressed(Key::ArrowLeft) {
            match folder {
                Some((key, true)) => {
                    *choice = Some(Choice::Fold(key.clone(), false));
                    None
                }
                _ => parent(),
            }
        } else {
            None
        };
        let Some(target) = target else {
            return;
        };
        let id = rows[target].id;
        ctx.memory_mut(|memory| memory.request_focus(id));
        let top = target as f32 * theme::ROW_HEIGHT;
        let lowest = top + theme::ROW_HEIGHT - self.sidebar.height;
        if top < self.sidebar.offset {
            self.sidebar.scroll_to = Some(top);
        } else if lowest > self.sidebar.offset {
            self.sidebar.scroll_to = Some(lowest);
        }
    }

    fn tree_row(&self, ui: &mut Ui, row: &Row, choice: &mut Option<Choice>) {
        let size = vec2(ui.available_width(), theme::ROW_HEIGHT);
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, row.id, Sense::click());
        let source = match &row.item {
            Item::Log(index) => Some(&self.catalog.channels[*index].name),
            Item::File(index) => Some(&self.files[*index].path),
            _ => None,
        };
        let chosen = match (&self.scope, source) {
            (Scope::All, None) => matches!(row.item, Item::Everything),
            (Scope::Channels(channels), Some(source)) => channels.contains(source),
            _ => false,
        };
        let painter = ui.painter_at(rect);
        if chosen {
            painter.rect_filled(rect, 4.0, theme::selected());
        } else if response.hovered() {
            painter.rect_filled(rect, 4.0, theme::hover());
        }
        if response.has_focus() {
            let stroke = Stroke::new(1.0_f32, theme::accent());
            painter.rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);
        }
        let mut x = rect.left() + 2.0 + row.depth as f32 * INDENT;
        let mut icon = |icon: Option<Icon>, color| {
            let area = Rect::from_min_size(pos2(x, rect.top()), vec2(18.0, rect.height()));
            if let Some(icon) = icon {
                icons::paint(&painter, area, icon, color);
            }
            x += 18.0;
        };
        let plain = if chosen {
            theme::accent()
        } else {
            theme::muted()
        };
        let mut color = theme::ink();
        let mut status = (String::new(), theme::hint());
        match &row.item {
            Item::Everything => {
                icon(None, plain);
                icon(Some(Icon::Everything), plain);
            }
            Item::Folder {
                icon: look, open, ..
            } => {
                let arrow = if *open {
                    Icon::Expanded
                } else {
                    Icon::Collapsed
                };
                icon(Some(arrow), theme::muted());
                icon(Some(*look), theme::muted());
            }
            Item::Log(index) => {
                self.check_box(&mut icon, chosen);
                icon(Some(Icon::Log), plain);
                let channel = &self.catalog.channels[*index];
                status.0 = log_status(channel);
                // A log without anything to read stays in its place, but it does not stand out.
                if channel.extent.is_some() && channel.records().is_none_or(|records| records == 0)
                {
                    color = theme::hint();
                }
            }
            Item::File(index) => {
                self.check_box(&mut icon, chosen);
                icon(Some(Icon::File), plain);
                match self.files[*index].records {
                    Ok(records) => status.0 = text::number(records),
                    Err(_) => {
                        color = theme::error();
                        status = (text::state_unavailable().into(), theme::error());
                    }
                }
            }
            Item::OpenFile => {
                icon(None, theme::accent());
                icon(Some(Icon::Open), theme::accent());
                color = theme::accent();
            }
        }
        let mut right = rect.right() - 6.0;
        if let Item::File(index) = &row.item
            && self.close_button(ui, row.id, rect)
        {
            *choice = Some(Choice::CloseFile(self.files[*index].path.clone()));
        }
        if matches!(row.item, Item::File(_)) {
            right -= 20.0;
        }
        if !status.0.is_empty() {
            let font = FontId::proportional(11.0);
            let place = pos2(right, rect.center().y);
            let area = painter.text(place, Align2::RIGHT_CENTER, &status.0, font, status.1);
            right = area.left();
        }
        let area = Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom()));
        theme::paint_cells(ui, area, &[(&row.label, color, area.width())]);
        response.widget_info(|| {
            let label = match status.0.as_str() {
                "" => row.label.clone(),
                status => format!("{} · {status}", row.label),
            };
            WidgetInfo::selected(WidgetType::SelectableLabel, true, chosen, label)
        });
        self.row_clicked(ui, row, source, &response, choice);
        self.row_menu(row, source, chosen, &response, choice);
        // Only a row under the pointer or with the focus builds its explanation.
        response.on_hover_ui(|ui| match &row.item {
            Item::Everything => drop(ui.label(text::global_search_hint())),
            Item::Log(index) => log_tooltip(ui, &self.catalog.channels[*index]),
            Item::File(index) => {
                let file = &self.files[*index];
                ui.label(&*file.path);
                if let Err(error) = file.records {
                    ui.colored_label(theme::error(), text::error(error));
                }
            }
            Item::Folder { .. } | Item::OpenFile => drop(ui.label(&row.label)),
        });
    }

    /// Fills the place of the arrow of a folder, so that every icon stays aligned.
    fn check_box(&self, icon: &mut dyn FnMut(Option<Icon>, egui::Color32), chosen: bool) {
        let look = if chosen {
            Icon::Checked
        } else {
            Icon::Unchecked
        };
        icon(self.sidebar.multiple.then_some(look), theme::ink());
    }

    /// Removes a file from the list without touching the file itself.
    fn close_button(&self, ui: &mut Ui, id: Id, row: Rect) -> bool {
        let area = Rect::from_center_size(
            pos2(row.right() - 12.0, row.center().y),
            vec2(18.0, theme::ROW_HEIGHT - 4.0),
        );
        let close = ui.interact(area, id.with("close"), Sense::click());
        let color = if close.hovered() || close.has_focus() {
            theme::ink()
        } else {
            theme::hint()
        };
        icons::paint(ui.painter(), area, Icon::Close, color);
        close.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text::close_file()));
        close.on_hover_text(text::close_file()).clicked()
    }

    fn row_clicked(
        &self,
        ui: &Ui,
        row: &Row,
        source: Option<&Arc<str>>,
        response: &Response,
        choice: &mut Option<Choice>,
    ) {
        if !response.clicked() {
            return;
        }
        // The arrow keys continue from the row that was clicked.
        response.request_focus();
        let toggle = self.sidebar.multiple || ui.input(|input| input.modifiers.command);
        *choice = match (&row.item, source) {
            (Item::Everything, _) => Some(Choice::Everything),
            (Item::Folder { key, open, .. }, _) => Some(Choice::Fold(key.clone(), !open)),
            (Item::OpenFile, _) => Some(Choice::OpenFiles),
            (Item::File(index), _) if self.files[*index].records.is_err() => None,
            (_, Some(source)) if toggle => Some(Choice::Toggle(source.clone())),
            (_, Some(source)) => Some(Choice::Only(source.clone())),
            _ => None,
        };
    }

    fn row_menu(
        &self,
        row: &Row,
        source: Option<&Arc<str>>,
        chosen: bool,
        response: &Response,
        choice: &mut Option<Choice>,
    ) {
        if matches!(row.item, Item::OpenFile | Item::Everything) {
            return;
        }
        response.context_menu(|ui| {
            let mut entry = |ui: &mut Ui, enabled, label, action: Choice| {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    *choice = Some(action);
                    ui.close();
                }
            };
            if let Item::Folder { key, .. } = &row.item {
                let all = |open| Choice::FoldAll(key.clone(), open);
                entry(ui, true, text::expand_all(), all(true));
                entry(ui, true, text::collapse_all(), all(false));
            }
            let Some(source) = source else {
                return;
            };
            let name = || source.clone();
            let readable = match row.item {
                Item::File(index) => self.files[index].records.is_ok(),
                _ => true,
            };
            entry(ui, readable, text::open_log(), Choice::Only(name()));
            let label = if chosen {
                text::remove_log()
            } else {
                text::add_log()
            };
            entry(ui, readable, label, Choice::Toggle(name()));
            if let Item::Log(index) = row.item {
                let indexed = !matches!(
                    self.service.index_state(source),
                    None | Some(IndexState::Disabled)
                );
                let enabled = self.catalog.channels[index].indexable && !indexed;
                entry(ui, enabled, text::index_log(), Choice::Index(name()));
            } else {
                entry(ui, true, text::close_file(), Choice::CloseFile(name()));
            }
            ui.separator();
            if ui.button(text::copy_name()).clicked() {
                ui.ctx().copy_text(source.to_string());
                ui.close();
            }
        });
    }

    /// Opens or closes a folder with all the ones inside it.
    fn fold_all(&mut self, key: &str, open: bool) {
        let sidebar = &mut self.sidebar;
        let mut found = vec![key.to_owned()];
        if key == Section::Applications.key() {
            tree::keys(&sidebar.tree.applications, &mut found);
        } else if let Some(folder) = sidebar.tree.find(key) {
            tree::keys(&folder.children, &mut found);
        }
        for key in found {
            if open {
                sidebar.expanded.insert(key);
            } else {
                sidebar.expanded.remove(&key);
            }
        }
    }

    pub(super) fn choose_files(&mut self) {
        if self.files_job.is_none() {
            let dialog = Dialog::new(text::open_files_title(), text::evtx_description());
            self.files_job = Some(self.service.choose_files(dialog));
        }
    }

    fn apply_choice(&mut self, choice: Choice) {
        match choice {
            Choice::Fold(key, open) => {
                if open {
                    self.sidebar.expanded.insert(key);
                } else {
                    self.sidebar.expanded.remove(&key);
                }
                self.list_tree();
            }
            Choice::FoldAll(key, open) => {
                self.fold_all(&key, open);
                self.list_tree();
            }
            Choice::Everything => self.search_everything(),
            Choice::OpenFiles => self.choose_files(),
            Choice::Index(channel) => self.enable_indexes(vec![channel]),
            Choice::Only(channel) => self.set_scope(Scope::Channels(vec![channel])),
            Choice::Toggle(channel) => {
                let mut channels = match &self.scope {
                    Scope::All => Vec::new(),
                    Scope::Channels(channels) => channels.clone(),
                };
                match channels.iter().position(|name| *name == channel) {
                    Some(index) => drop(channels.remove(index)),
                    None => channels.push(channel),
                }
                // There is always something to show.
                if !channels.is_empty() {
                    self.set_scope(Scope::Channels(channels));
                }
            }
            Choice::CloseFile(path) => {
                self.files.retain(|file| file.path != path);
                self.list_tree();
                if let Scope::Channels(channels) = &self.scope
                    && channels.contains(&path)
                {
                    let mut rest = channels.clone();
                    rest.retain(|channel| *channel != path);
                    if rest.is_empty() {
                        rest.push(PRIMARY_CHANNELS[0].into());
                    }
                    self.set_scope(Scope::Channels(rest));
                }
            }
        }
    }
}

/// Number of records, or the reason why there is nothing to read.
fn log_status(channel: &ChannelInfo) -> String {
    let records = channel.records().filter(|records| *records > 0);
    match channel.extent {
        _ if records.is_some() => records.map(text::number).unwrap_or_default(),
        Some(Err(error)) if error.kind == ErrorKind::AccessDenied => {
            text::state_restricted().into()
        }
        _ if !channel.enabled => text::state_disabled().into(),
        Some(Ok(_)) => text::state_empty().into(),
        Some(Err(_)) => text::state_unavailable().into(),
        None => String::new(),
    }
}

fn log_tooltip(ui: &mut Ui, channel: &ChannelInfo) {
    ui.strong(&*channel.name);
    if !channel.publisher.is_empty() {
        ui.label(format!("{}: {}", text::provider(), channel.publisher));
    }
    let kind = channel.kind.map(|kind| match kind {
        ChannelKind::Admin => text::kind_admin(),
        ChannelKind::Operational => text::kind_operational(),
        ChannelKind::Analytic => text::kind_analytic(),
        ChannelKind::Debug => text::kind_debug(),
    });
    let disabled = (!channel.enabled).then(text::state_disabled);
    let states: Vec<_> = kind.into_iter().chain(disabled).collect();
    if !states.is_empty() {
        ui.label(states.join(" · "));
    }
    match channel.extent {
        Some(Ok(records)) => drop(ui.label(text::event_count(records))),
        Some(Err(error)) => drop(ui.colored_label(theme::warning(), text::error(error))),
        None => {}
    }
}
