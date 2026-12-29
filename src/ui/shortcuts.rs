//! Keyboard shortcuts of the window.

use eframe::egui::{self, Event, Key, KeyboardShortcut, Modifiers};

use super::{DetailTab, RustyEvents, text};

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

pub(super) const REFRESH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F5);
pub(super) const BACK: KeyboardShortcut = KeyboardShortcut::new(Modifiers::ALT, Key::ArrowLeft);
pub(super) const OPEN: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::O);
pub(super) const EXPORT: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::S);
pub(super) const SEARCH: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::F);
pub(super) const GLOBAL_SEARCH: KeyboardShortcut = KeyboardShortcut::new(CTRL_SHIFT, Key::F);
pub(super) const FIND_LOG: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::L);
pub(super) const FILTER: KeyboardShortcut = KeyboardShortcut::new(CTRL_SHIFT, Key::L);
pub(super) const GROUP: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::G);
pub(super) const STATISTICS: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::E);
pub(super) const LIVE: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::D);
pub(super) const INDEXES: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::I);
const NEWER: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::PageUp);
const OLDER: KeyboardShortcut = KeyboardShortcut::new(CTRL, Key::PageDown);
const TABS: [(Key, DetailTab); 3] = [
    (Key::Num1, DetailTab::General),
    (Key::Num2, DetailTab::Details),
    (Key::Num3, DetailTab::Xml),
];

/// Every shortcut with its description, for the list in the options.
pub(super) fn list(ctx: &egui::Context) -> Vec<(&'static str, String)> {
    let mut list: Vec<_> = [
        (text::refresh(), REFRESH),
        (text::search_hint(), SEARCH),
        (text::global_search(), GLOBAL_SEARCH),
        (text::filter(), FILTER),
        (text::find_log(), FIND_LOG),
        (text::open_files(), OPEN),
        (text::export_all_csv(), EXPORT),
        (text::live(), LIVE),
        (text::group(), GROUP),
        (text::statistics(), STATISTICS),
        (text::indexes(), INDEXES),
        (text::back(), BACK),
    ]
    .into_iter()
    .map(|(label, shortcut)| (label, ctx.format_shortcut(&shortcut)))
    .collect();
    let ctrl = ctx.format_modifiers(CTRL);
    list.extend([
        (text::copy(), format!("{ctrl}+C")),
        (text::shortcut_detail_tabs(), format!("{ctrl}+1 · 2 · 3")),
        (
            text::shortcut_pages(),
            format!("{ctrl}+{}", text::page_keys()),
        ),
        (text::shortcut_rows(), "↑ ↓ ← →".into()),
    ]);
    list
}

impl RustyEvents {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed =
            |shortcut: KeyboardShortcut| ctx.input_mut(|input| input.consume_shortcut(&shortcut));
        // A shortcut with more keys goes before the one that it contains.
        if pressed(GLOBAL_SEARCH) {
            self.search_everything();
        }
        if pressed(FILTER) {
            self.filters_open = !self.filters_open;
        }
        if pressed(REFRESH) {
            self.refresh();
        }
        if pressed(SEARCH) {
            self.focus_search = true;
        }
        if pressed(FIND_LOG) {
            self.sidebar.focus_search = true;
        }
        if pressed(OPEN) {
            self.choose_files();
        }
        if pressed(EXPORT) {
            self.export_results();
        }
        if pressed(GROUP) {
            self.toggle_groups();
        }
        if pressed(STATISTICS) {
            self.toggle_statistics();
        }
        if pressed(LIVE) && self.can_go_live() {
            self.toggle_live();
        }
        if pressed(INDEXES) {
            self.indexes.open = !self.indexes.open;
        }
        if pressed(BACK) {
            self.go_back();
        }
        if self.live.is_none() && !self.grouped {
            if pressed(OLDER)
                && let Some(position) = self.older.clone()
            {
                self.go_older(&position);
            }
            if pressed(NEWER) {
                self.go_newer();
            }
        }
        for (key, tab) in TABS {
            if pressed(KeyboardShortcut::new(CTRL, key)) {
                self.tab = tab;
            }
        }
        self.copy_shortcut(ctx);
    }

    /// Copies the visible detail, unless the user is writing or has selected some text.
    fn copy_shortcut(&self, ctx: &egui::Context) {
        let copying = ctx.input(|input| input.events.contains(&Event::Copy));
        if !copying || ctx.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let labels = ctx.plugin::<egui::text_selection::LabelSelectionState>();
        if labels.lock().has_selection() {
            return;
        }
        if let Some(content) = self.detail_text() {
            ctx.copy_text(content);
        }
    }

    pub(super) fn search_everything(&mut self) {
        self.focus_search = true;
        if self.catalog.complete {
            self.set_scope(super::Scope::All);
        }
    }
}
