// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! The history window: sidebar (views and sending apps), message list and
//! message detail, built in code with libadwaita widgets.
//!
//! ```text
//! OverlaySplitView ── sidebar: views + apps
//!                  └─ NavigationSplitView ── list (search, banner, rows by day)
//!                                         └─ detail
//! ```
//!
//! Breakpoints fold it to two panes, then one, on narrow windows. The
//! window only renders and reports; every change goes through an `app.*`
//! action handled in `gui/mod.rs`.

use super::markup;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use pushcenter_core::engine::SharedStore;
use pushcenter_core::{Query, StoredMessage};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

const RELOAD_SIDEBAR: u8 = 1;
const RELOAD_LIST: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
    Emergency,
    App(u64),
}

struct RowInfo {
    id: u64,
    date: i64,
    row: gtk::ListBoxRow,
    dot: gtk::Box,
    title: gtk::Label,
}

struct Detail {
    stack: gtk::Stack,
    avatar: adw::Avatar,
    app: gtk::Label,
    time: gtk::Label,
    priority: gtk::Label,
    title: gtk::Label,
    body: gtk::Label,
    link: gtk::Button,
    emergency: gtk::Box,
    ack: gtk::Button,
    acked: gtk::Label,
    read_button: gtk::Button,
    copy_button: gtk::Button,
    delete_button: gtk::Button,
    open_button: gtk::Button,
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    store: SharedStore,
    icon_dir: Option<PathBuf>,
    textures: RefCell<HashMap<String, Option<gdk::Texture>>>,
    toasts: adw::ToastOverlay,
    outer: adw::OverlaySplitView,
    inner: adw::NavigationSplitView,
    sidebar: gtk::ListBox,
    sidebar_filters: RefCell<Vec<Option<Filter>>>,
    list: gtk::ListBox,
    list_scroll: gtk::ScrolledWindow,
    list_stack: gtk::Stack,
    empty: adw::StatusPage,
    list_title: adw::WindowTitle,
    mark_all: gtk::Button,
    banner: adw::Banner,
    search_bar: gtk::SearchBar,
    search: gtk::SearchEntry,
    rows: Rc<RefCell<Vec<RowInfo>>>,
    filter: Cell<Filter>,
    selected: Cell<Option<u64>>,
    suppress: Cell<bool>,
    /// Rebuilds waiting for the next idle moment (`RELOAD_*` bits).
    pending: Cell<u8>,
    detail: Detail,
}

impl MainWindow {
    pub fn new(
        app: &adw::Application,
        store: SharedStore,
        icon_dir: Option<PathBuf>,
        demo: bool,
    ) -> Rc<Self> {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(if demo {
                "PushCenter (demo)"
            } else {
                "PushCenter"
            })
            .default_width(1120)
            .default_height(720)
            .width_request(360)
            .height_request(420)
            .build();

        // ---- sidebar
        let sidebar = gtk::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk::SelectionMode::Single)
            .build();
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&primary_menu())
            .primary(true)
            .tooltip_text("Main Menu")
            .build();
        let sidebar_header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("PushCenter", ""))
            .build();
        sidebar_header.pack_end(&menu_button);
        let sidebar_view = adw::ToolbarView::new();
        // Pixels, so labels fit whatever the text scale.
        sidebar_view.set_width_request(220);
        sidebar_view.add_top_bar(&sidebar_header);
        sidebar_view.set_content(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&sidebar)
                .build(),
        ));

        // ---- list
        let list = gtk::ListBox::builder()
            .css_classes(["message-list"])
            .selection_mode(gtk::SelectionMode::Single)
            .show_separators(true)
            .build();
        let list_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let empty = adw::StatusPage::builder()
            .icon_name("preferences-system-notifications-symbolic")
            .title("No Messages")
            .build();
        let list_stack = gtk::Stack::new();
        list_stack.add_named(&list_scroll, Some("list"));
        list_stack.add_named(&empty, Some("empty"));

        let list_title = adw::WindowTitle::new("All Messages", "");
        let list_header = adw::HeaderBar::builder().title_widget(&list_title).build();
        let show_sidebar = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text("Show Sidebar")
            .visible(false)
            .build();
        list_header.pack_start(&show_sidebar);
        let search_toggle = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text("Search (Ctrl+F)")
            .build();
        let mark_all = gtk::Button::builder()
            .icon_name("mail-read-symbolic")
            .tooltip_text("Mark All Read (Shift+M)")
            .build();
        list_header.pack_end(&search_toggle);
        list_header.pack_end(&mark_all);
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search messages")
            .hexpand(true)
            .build();
        let search_bar = gtk::SearchBar::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(480)
                    .child(&search)
                    .build(),
            )
            .build();
        search_bar.connect_entry(&search);
        search_toggle
            .bind_property("active", &search_bar, "search-mode-enabled")
            .bidirectional()
            .build();
        let banner = adw::Banner::new("");
        let list_view = adw::ToolbarView::new();
        list_view.set_width_request(320);
        list_view.add_top_bar(&list_header);
        list_view.add_top_bar(&search_bar);
        list_view.add_top_bar(&banner);
        list_view.set_content(Some(&list_stack));

        // ---- detail
        let (detail_view, detail) = build_detail();

        // ---- split views
        let inner = adw::NavigationSplitView::builder()
            .min_sidebar_width(300.0)
            .max_sidebar_width(440.0)
            .sidebar_width_fraction(0.42)
            .sidebar(&adw::NavigationPage::new(&list_view, "Messages"))
            .content(&adw::NavigationPage::new(&detail_view, "Message"))
            .build();
        let outer = adw::OverlaySplitView::builder()
            .min_sidebar_width(200.0)
            .max_sidebar_width(260.0)
            .sidebar(&sidebar_view)
            .content(&inner)
            .build();
        outer
            .bind_property("collapsed", &show_sidebar, "visible")
            .sync_create()
            .build();
        show_sidebar
            .bind_property("active", &outer, "show-sidebar")
            .bidirectional()
            .build();

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&outer));
        window.set_content(Some(&toasts));

        // Narrow windows: first hide the sidebar, then show one pane.
        if let Ok(cond) = adw::BreakpointCondition::parse("max-width: 900sp") {
            let bp = adw::Breakpoint::new(cond);
            bp.add_setter(&outer, "collapsed", Some(&true.to_value()));
            window.add_breakpoint(bp);
        }
        if let Ok(cond) = adw::BreakpointCondition::parse("max-width: 620sp") {
            let bp = adw::Breakpoint::new(cond);
            bp.add_setter(&outer, "collapsed", Some(&true.to_value()));
            bp.add_setter(&inner, "collapsed", Some(&true.to_value()));
            window.add_breakpoint(bp);
        }

        let this = Rc::new(Self {
            window,
            store,
            icon_dir,
            textures: RefCell::new(HashMap::new()),
            toasts,
            outer,
            inner,
            sidebar,
            sidebar_filters: RefCell::new(Vec::new()),
            list,
            list_scroll,
            list_stack,
            empty,
            list_title,
            mark_all,
            banner,
            search_bar,
            search,
            rows: Rc::new(RefCell::new(Vec::new())),
            filter: Cell::new(Filter::All),
            selected: Cell::new(None),
            suppress: Cell::new(false),
            pending: Cell::new(0),
            detail,
        });
        this.connect_signals();
        this
    }

    fn connect_signals(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.sidebar.connect_row_selected(move |_, row| {
            let (Some(w), Some(row)) = (weak.upgrade(), row) else {
                return;
            };
            if w.suppress.get() {
                return;
            }
            let filter = w
                .sidebar_filters
                .borrow()
                .get(row.index() as usize)
                .copied()
                .flatten();
            tracing::debug!(index = row.index(), ?filter, "sidebar row selected");
            if let Some(f) = filter {
                w.filter.set(f);
                w.schedule(RELOAD_LIST);
                if w.outer.is_collapsed() {
                    w.outer.set_show_sidebar(false);
                }
            }
        });

        let weak = Rc::downgrade(self);
        self.list.connect_row_selected(move |_, row| {
            let (Some(w), Some(row)) = (weak.upgrade(), row) else {
                return;
            };
            if w.suppress.get() {
                return;
            }
            let id = w.rows.borrow().get(row.index() as usize).map(|r| r.id);
            tracing::debug!(index = row.index(), ?id, "list row selected");
            if let Some(id) = id {
                w.selected.set(Some(id));
                w.show_detail();
            }
        });
        // Only a deliberate open marks a message read: a click, Enter, or
        // j/k. Plain selection (including GTK selecting the first row when
        // the list gets focus) just shows it.
        let weak = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, row| {
            let Some(w) = weak.upgrade() else { return };
            let id = w.rows.borrow().get(row.index() as usize).map(|r| r.id);
            if let Some(id) = id {
                w.selected.set(Some(id));
                w.show_detail();
                w.act("app.message-opened", Some(&id.to_variant()));
            }
            w.inner.set_show_content(true);
        });

        // Day headers ("Today", "Yesterday", ...).
        let rows = Rc::downgrade(&self.rows);
        self.list.set_header_func(move |row, before| {
            let Some(rows) = rows.upgrade() else { return };
            let rows = rows.borrow();
            let date_of = |r: &gtk::ListBoxRow| rows.get(r.index() as usize).map(|i| i.date);
            let (Some(this_date), prev) = (date_of(row), before.and_then(date_of)) else {
                return;
            };
            if prev.map(day_key) == Some(day_key(this_date)) {
                row.set_header(None::<&gtk::Widget>);
            } else {
                let label = gtk::Label::builder()
                    .label(day_label(this_date))
                    .xalign(0.0)
                    .css_classes(["day-header", "dim-label"])
                    .build();
                row.set_header(Some(&label));
            }
        });

        let weak = Rc::downgrade(self);
        self.search.connect_search_changed(move |_| {
            if let Some(w) = weak.upgrade() {
                w.schedule(RELOAD_LIST);
            }
        });
        let weak = Rc::downgrade(self);
        self.search_bar
            .connect_search_mode_enabled_notify(move |bar| {
                if !bar.is_search_mode()
                    && let Some(w) = weak.upgrade()
                    && !w.search.text().is_empty()
                {
                    w.search.set_text("");
                }
            });

        let weak = Rc::downgrade(self);
        self.mark_all.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.mark_view_read();
            }
        });

        self.install_keys();
    }

    fn install_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak: Weak<Self> = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(w) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            if ctrl && matches!(key, gdk::Key::f | gdk::Key::F) {
                w.start_search();
                return glib::Propagation::Stop;
            }
            if ctrl || state.contains(gdk::ModifierType::ALT_MASK) || w.typing() {
                return glib::Propagation::Proceed;
            }
            let handled = match key {
                gdk::Key::j => w.move_selection(1),
                gdk::Key::k => w.move_selection(-1),
                gdk::Key::m => w.on_selected("app.toggle-read"),
                gdk::Key::M => {
                    w.mark_view_read();
                    true
                }
                gdk::Key::o => w.on_selected("app.open-url"),
                gdk::Key::c => w.on_selected("app.copy-message"),
                gdk::Key::a => w.on_selected("app.ack"),
                gdk::Key::Delete => w.on_selected("app.delete-message"),
                gdk::Key::slash => {
                    w.start_search();
                    true
                }
                _ => false,
            };
            if handled {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);
    }

    /// True when keyboard focus is in a text field.
    fn typing(&self) -> bool {
        gtk::prelude::GtkWindowExt::focus(&self.window).is_some_and(|f| {
            f.is::<gtk::Text>() || f.is::<gtk::TextView>() || f.is::<gtk::Editable>()
        })
    }

    fn start_search(&self) {
        self.search_bar.set_search_mode(true);
        self.search.grab_focus();
    }

    fn on_selected(&self, action: &str) -> bool {
        match self.selected.get() {
            Some(id) => {
                self.act(action, Some(&id.to_variant()));
                true
            }
            None => false,
        }
    }

    fn move_selection(&self, delta: i32) -> bool {
        let rows = self.rows.borrow();
        if rows.is_empty() {
            return false;
        }
        let current = self
            .selected
            .get()
            .and_then(|id| rows.iter().position(|r| r.id == id));
        let next = match current {
            None => 0,
            Some(i) => (i as i32 + delta).clamp(0, rows.len() as i32 - 1) as usize,
        };
        let (row, id) = (rows[next].row.clone(), rows[next].id);
        drop(rows);
        self.list.select_row(Some(&row));
        row.grab_focus();
        self.act("app.message-opened", Some(&id.to_variant()));
        true
    }

    fn mark_view_read(&self) {
        match self.filter.get() {
            Filter::App(aid) => self.act("app.mark-app-read", Some(&aid.to_variant())),
            _ => self.act("app.mark-all-read", None),
        }
    }

    /// Trigger an action as if from a widget in this window.
    fn act(&self, action: &str, param: Option<&glib::Variant>) {
        if let Err(e) = WidgetExt::activate_action(&self.window, action, param) {
            tracing::warn!("action {action} failed: {e}");
        }
    }

    // ------------------------------------------------------------ public API

    pub fn toast(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::new(text));
    }

    /// Connection line under the list title.
    pub fn set_status(&self, text: &str) {
        self.list_title.set_subtitle(text);
    }

    /// Show or hide the banner above the list, with an optional button
    /// that triggers an action.
    pub fn set_banner(&self, text: Option<&str>, button: Option<(&str, &str)>) {
        match text {
            Some(t) => {
                self.banner.set_title(t);
                match button {
                    Some((label, action)) => {
                        self.banner.set_button_label(Some(label));
                        self.banner.set_action_name(Some(action));
                    }
                    None => {
                        self.banner.set_button_label(None);
                        self.banner.set_action_name(None);
                    }
                }
                self.banner.set_revealed(true);
            }
            None => self.banner.set_revealed(false),
        }
    }

    /// Rebuild sidebar and list once the current input event is done.
    ///
    /// Rebuilding destroys row widgets. Doing that inside a click handler
    /// (directly or via an action it triggers) leaves GTK holding a pointer
    /// grab on a destroyed row, after which clicks land in the wrong place;
    /// deferring to idle avoids that and merges bursts of refreshes.
    pub fn refresh(self: &Rc<Self>) {
        self.schedule(RELOAD_SIDEBAR | RELOAD_LIST);
    }

    fn schedule(self: &Rc<Self>, what: u8) {
        let before = self.pending.get();
        self.pending.set(before | what);
        if before != 0 {
            return; // already queued
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            let Some(w) = weak.upgrade() else { return };
            let todo = w.pending.replace(0);
            if todo & RELOAD_SIDEBAR != 0 {
                w.reload_sidebar();
            }
            if todo & RELOAD_LIST != 0 {
                w.reload_list();
            }
        });
    }

    /// Immediate rebuild, for callers outside input handlers that need the
    /// rows to exist right away.
    fn refresh_now(&self) {
        self.pending.set(0);
        self.reload_sidebar();
        self.reload_list();
    }

    /// Select a message, switching to "All" if the current view hides it.
    pub fn show_message(&self, id: u64) {
        let visible = self.rows.borrow().iter().any(|r| r.id == id);
        if !visible {
            self.filter.set(Filter::All);
            self.search.set_text("");
            self.search_bar.set_search_mode(false);
            self.refresh_now();
        }
        let row = self
            .rows
            .borrow()
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.row.clone());
        if let Some(row) = row {
            self.list.select_row(Some(&row));
            row.grab_focus();
        } else {
            self.selected.set(Some(id));
            self.show_detail();
        }
        self.inner.set_show_content(true);
    }

    pub fn forget_selection(&self, id: u64) {
        if self.selected.get() == Some(id) {
            self.selected.set(None);
        }
    }

    /// Restyle one row and the detail after a read-state change, without
    /// rebuilding the list.
    pub fn update_read_state(self: &Rc<Self>, id: u64, read: bool) {
        if let Some(info) = self.rows.borrow().iter().find(|r| r.id == id) {
            style_read(info, read);
        }
        if self.selected.get() == Some(id) {
            self.update_read_button(read);
        }
        self.schedule(RELOAD_SIDEBAR);
    }

    // ------------------------------------------------------------ sidebar

    fn reload_sidebar(&self) {
        let (unread, pending, apps) = {
            let store = self.store.lock().expect("store poisoned");
            (
                store.unread_count().unwrap_or(0),
                store.pending_acks().map(|v| v.len() as u64).unwrap_or(0),
                store.apps().unwrap_or_default(),
            )
        };
        self.suppress.set(true);
        self.sidebar.remove_all();
        let mut filters = Vec::new();

        let fixed: [(Filter, &str, &str, u64); 3] = [
            (
                Filter::All,
                "All Messages",
                "preferences-system-notifications-symbolic",
                0,
            ),
            (Filter::Unread, "Unread", "mail-unread-symbolic", unread),
            (
                Filter::Emergency,
                "Emergency",
                "dialog-warning-symbolic",
                pending,
            ),
        ];
        for (f, name, icon, count) in fixed {
            let image = gtk::Image::from_icon_name(icon);
            self.sidebar.append(&sidebar_row(
                image.upcast_ref(),
                name,
                count,
                f == Filter::Emergency,
            ));
            filters.push(Some(f));
        }
        if !apps.is_empty() {
            let header = gtk::Label::builder()
                .label("Apps")
                .xalign(0.0)
                .css_classes(["sidebar-section", "dim-label", "caption-heading"])
                .build();
            let row = gtk::ListBoxRow::builder()
                .child(&header)
                .selectable(false)
                .activatable(false)
                .build();
            self.sidebar.append(&row);
            filters.push(None);
        }
        for a in &apps {
            let avatar = adw::Avatar::new(24, Some(&a.app), true);
            if let Some(t) = a.icon.as_deref().and_then(|i| self.texture(i)) {
                avatar.set_custom_image(Some(&t));
            }
            self.sidebar
                .append(&sidebar_row(avatar.upcast_ref(), &a.app, a.unread, false));
            filters.push(Some(Filter::App(a.aid)));
        }
        // An app filter whose app disappeared falls back to All.
        let current = self.filter.get();
        let index = filters
            .iter()
            .position(|f| *f == Some(current))
            .unwrap_or_else(|| {
                self.filter.set(Filter::All);
                0
            });
        *self.sidebar_filters.borrow_mut() = filters;
        if let Some(row) = self.sidebar.row_at_index(index as i32) {
            self.sidebar.select_row(Some(&row));
        }
        self.suppress.set(false);
    }

    // ------------------------------------------------------------ list

    fn query(&self) -> Query {
        let search = self.search.text().trim().to_string();
        let mut q = Query {
            search: (!search.is_empty()).then_some(search),
            limit: 500,
            ..Default::default()
        };
        match self.filter.get() {
            Filter::All => {}
            Filter::Unread => q.unread_only = true,
            Filter::Emergency => q.min_priority = Some(2),
            Filter::App(aid) => q.aid = Some(aid),
        }
        q
    }

    fn reload_list(&self) {
        let items = self
            .store
            .lock()
            .expect("store poisoned")
            .list(&self.query());
        let items = match items {
            Ok(v) => v,
            Err(e) => {
                self.toast(&format!("Could not read history: {e}"));
                Vec::new()
            }
        };

        let scroll = self.list_scroll.vadjustment().value();
        self.suppress.set(true);
        self.list.remove_all();
        // Fill `rows` first and append afterwards: appending runs the
        // header callback, which reads `rows`.
        let infos: Vec<RowInfo> = items.iter().map(|sm| self.build_row(sm)).collect();
        let widgets: Vec<gtk::ListBoxRow> = infos.iter().map(|r| r.row.clone()).collect();
        *self.rows.borrow_mut() = infos;
        for row in &widgets {
            self.list.append(row);
        }
        self.list.invalidate_headers();
        let selected_row = self.selected.get().and_then(|id| {
            self.rows
                .borrow()
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.row.clone())
        });
        if let Some(row) = selected_row {
            self.list.select_row(Some(&row));
        }
        self.suppress.set(false);
        let adj = self.list_scroll.vadjustment();
        glib::idle_add_local_once(move || adj.set_value(scroll));

        // Title, empty state, buttons.
        let (title, empty_title, empty_desc, empty_icon) = match self.filter.get() {
            Filter::All => (
                "All Messages".to_string(),
                "No Messages Yet",
                "Messages sent to your Pushover account appear here.",
                "preferences-system-notifications-symbolic",
            ),
            Filter::Unread => (
                "Unread".to_string(),
                "All Caught Up",
                "Nothing unread.",
                "emblem-ok-symbolic",
            ),
            Filter::Emergency => (
                "Emergency".to_string(),
                "No Emergencies",
                "Emergency-priority messages appear here.",
                "emblem-ok-symbolic",
            ),
            Filter::App(aid) => (
                items
                    .first()
                    .map(|m| m.message.app.clone())
                    .unwrap_or_else(|| format!("App {aid}")),
                "No Messages",
                "",
                "preferences-system-notifications-symbolic",
            ),
        };
        self.list_title.set_title(&title);
        if self.query().search.is_some() {
            self.empty.set_title("No Results");
            self.empty.set_description(Some("Try a different search."));
            self.empty.set_icon_name(Some("system-search-symbolic"));
        } else {
            self.empty.set_title(empty_title);
            self.empty.set_description(Some(empty_desc));
            self.empty.set_icon_name(Some(empty_icon));
        }
        self.list_stack
            .set_visible_child_name(if items.is_empty() { "empty" } else { "list" });
        self.mark_all.set_sensitive(items.iter().any(|m| !m.read));
        self.show_detail();
    }

    fn texture(&self, icon: &str) -> Option<gdk::Texture> {
        if let Some(t) = self.textures.borrow().get(icon) {
            return t.clone();
        }
        let tex = self.icon_dir.as_ref().and_then(|dir| {
            let path = dir.join(format!("{icon}.png"));
            path.is_file()
                .then(|| gdk::Texture::from_filename(&path).ok())
                .flatten()
        });
        // Only remember successes, so an icon downloaded later shows up.
        if tex.is_some() {
            self.textures
                .borrow_mut()
                .insert(icon.to_string(), tex.clone());
        }
        tex
    }

    fn build_row(&self, sm: &StoredMessage) -> RowInfo {
        let m = &sm.message;
        let avatar = adw::Avatar::new(36, Some(&m.app), true);
        avatar.set_valign(gtk::Align::Start);
        if let Some(t) = m.icon.as_deref().and_then(|i| self.texture(i)) {
            avatar.set_custom_image(Some(&t));
        }

        let title = gtk::Label::builder()
            .label(m.display_title())
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["row-title"])
            .build();
        let time = gtk::Label::builder()
            .label(short_time(m.date))
            .css_classes(["caption", "dim-label"])
            .valign(gtk::Align::Baseline)
            .build();
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        top.append(&title);
        top.append(&time);

        let meta = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if m.title.is_some() {
            meta.append(
                &gtk::Label::builder()
                    .label(&m.app)
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(["caption", "dim-label"])
                    .build(),
            );
        }
        let badge = if m.priority >= pushcenter_core::model::PRIORITY_EMERGENCY && m.acked {
            Some(("Acknowledged", "acked"))
        } else {
            priority_badge(m.priority)
        };
        if let Some((text, class)) = badge {
            meta.append(
                &gtk::Label::builder()
                    .label(text)
                    .css_classes(["priority-badge", class])
                    .build(),
            );
        }

        let preview_text = markup::to_plain(&m.message, m.html)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let preview = gtk::Label::builder()
            .label(&preview_text)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(2)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(10)
            .max_width_chars(60)
            .css_classes(["dim-label", "row-preview"])
            .build();

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.append(&top);
        if meta.first_child().is_some() {
            text.append(&meta);
        }
        text.append(&preview);

        let dot = gtk::Box::builder()
            .css_classes(["unread-dot"])
            .valign(gtk::Align::Center)
            .halign(gtk::Align::Center)
            .build();

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(10)
            .margin_end(12)
            .build();
        content.append(&avatar);
        content.append(&text);
        content.append(&dot);

        let row = gtk::ListBoxRow::builder()
            .child(&content)
            .css_classes(["message-row"])
            .build();
        if let Some(class) = priority_class(m.priority) {
            row.add_css_class(class);
        }
        let info = RowInfo {
            id: m.id,
            date: m.date,
            row,
            dot,
            title,
        };
        style_read(&info, sm.read);
        info
    }

    // ------------------------------------------------------------ detail

    fn show_detail(&self) {
        let d = &self.detail;
        let stored = self.selected.get().and_then(|id| {
            self.store
                .lock()
                .expect("store poisoned")
                .get(id)
                .ok()
                .flatten()
        });
        let Some(sm) = stored else {
            d.stack.set_visible_child_name("empty");
            for b in [
                &d.read_button,
                &d.copy_button,
                &d.delete_button,
                &d.open_button,
            ] {
                b.set_visible(false);
            }
            return;
        };
        let m = &sm.message;
        let id = m.id.to_variant();
        d.stack.set_visible_child_name("message");

        d.avatar.set_text(Some(&m.app));
        d.avatar
            .set_custom_image(m.icon.as_deref().and_then(|i| self.texture(i)).as_ref());
        d.app.set_label(if m.app.is_empty() {
            "Unknown app"
        } else {
            &m.app
        });
        d.time.set_label(&long_time(m.date));
        match priority_text(m.priority) {
            Some(t) => {
                d.priority.set_label(t);
                d.priority.set_visible(true);
            }
            None => d.priority.set_visible(false),
        }
        d.title.set_label(m.display_title());

        let body = markup::to_pango(&m.message, m.html);
        if markup_is_valid(&body) {
            d.body.set_markup(&body);
        } else {
            d.body.set_text(&markup::to_plain(&m.message, m.html));
        }

        match &m.url {
            Some(url) => {
                let label = m
                    .url_title
                    .clone()
                    .or_else(|| Url::host_of(url))
                    .unwrap_or_else(|| "Open Link".into());
                d.link.set_label(&label);
                d.link.set_tooltip_text(Some(url));
                d.link.set_action_target_value(Some(&id));
                d.link.set_visible(true);
            }
            None => d.link.set_visible(false),
        }

        d.emergency.set_visible(m.needs_ack());
        d.ack.set_action_target_value(Some(&id));
        d.acked
            .set_visible(m.priority >= pushcenter_core::model::PRIORITY_EMERGENCY && m.acked);

        for b in [
            &d.read_button,
            &d.copy_button,
            &d.delete_button,
            &d.open_button,
        ] {
            b.set_action_target_value(Some(&id));
            b.set_visible(true);
        }
        d.open_button.set_visible(m.url.is_some());
        self.update_read_button(sm.read);
    }

    fn update_read_button(&self, read: bool) {
        let b = &self.detail.read_button;
        if read {
            b.set_icon_name("mail-unread-symbolic");
            b.set_tooltip_text(Some("Mark as Unread (M)"));
        } else {
            b.set_icon_name("mail-read-symbolic");
            b.set_tooltip_text(Some("Mark as Read (M)"));
        }
    }
}

/// Pango does not know `<a>` (GtkLabel handles links itself), so check a
/// copy with links turned into spans.
fn markup_is_valid(markup: &str) -> bool {
    let mut probe = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(i) = rest.find("<a ") {
        probe.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(end) => {
                probe.push_str("<span>");
                rest = &rest[i + end + 1..];
            }
            None => {
                rest = &rest[i..];
                break;
            }
        }
    }
    probe.push_str(rest);
    let probe = probe.replace("</a>", "</span>");
    gtk::pango::parse_markup(&probe, '\0').is_ok()
}

/// Tiny helper so the detail code reads naturally.
struct Url;
impl Url {
    fn host_of(url: &str) -> Option<String> {
        url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(|h| format!("Open {h}")))
    }
}

fn style_read(info: &RowInfo, read: bool) {
    info.dot.set_visible(!read);
    if read {
        info.row.remove_css_class("unread");
        info.title.remove_css_class("heading");
    } else {
        info.row.add_css_class("unread");
        info.title.add_css_class("heading");
    }
}

fn sidebar_row(icon: &gtk::Widget, name: &str, count: u64, alert: bool) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.append(icon);
    b.append(&label);
    if count > 0 {
        let c = gtk::Label::builder()
            .label(count.to_string())
            .css_classes(["unread-count"])
            .valign(gtk::Align::Center)
            .build();
        if alert {
            c.add_css_class("alert");
        }
        b.append(&c);
    }
    gtk::ListBoxRow::builder().child(&b).build()
}

fn build_detail() -> (adw::ToolbarView, Detail) {
    let header = adw::HeaderBar::builder().show_title(false).build();
    let icon_button = |icon: &str, tip: &str, action: &str| {
        gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(tip)
            .action_target(&0u64.to_variant())
            .action_name(action)
            .visible(false)
            .build()
    };
    let delete_button = icon_button(
        "user-trash-symbolic",
        "Delete from History (Delete)",
        "app.delete-message",
    );
    let read_button = icon_button("mail-read-symbolic", "Mark as Read (M)", "app.toggle-read");
    let copy_button = icon_button("edit-copy-symbolic", "Copy (C)", "app.copy-message");
    let open_button = icon_button("web-browser-symbolic", "Open Link (O)", "app.open-url");
    header.pack_end(&delete_button);
    header.pack_end(&copy_button);
    header.pack_end(&read_button);
    header.pack_end(&open_button);

    let avatar = adw::Avatar::new(48, None, true);
    let app = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["heading"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let time = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .build();
    let priority = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["caption", "priority-text"])
        .build();
    let who = gtk::Box::new(gtk::Orientation::Vertical, 2);
    who.set_valign(gtk::Align::Center);
    who.append(&app);
    who.append(&time);
    who.append(&priority);
    let sender = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    sender.append(&avatar);
    sender.append(&who);

    let ack = gtk::Button::builder()
        .label("Acknowledge")
        .action_target(&0u64.to_variant())
        .action_name("app.ack")
        .css_classes(["destructive-action", "pill"])
        .valign(gtk::Align::Center)
        .build();
    let emergency_heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    emergency_heading.append(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
    emergency_heading.append(
        &gtk::Label::builder()
            .label("Waiting for acknowledgement")
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );
    let emergency_text = gtk::Label::builder()
        .label("Pushover keeps repeating this alert until someone acknowledges it. Acknowledging here stops it on all your devices.")
        .wrap(true)
        .xalign(0.0)
        .build();
    ack.set_halign(gtk::Align::Start);
    let emergency = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["emergency-card"])
        .visible(false)
        .build();
    emergency.append(&emergency_heading);
    emergency.append(&emergency_text);
    emergency.append(&ack);
    let acked = gtk::Label::builder()
        .label("Acknowledged")
        .xalign(0.0)
        .css_classes(["success", "caption-heading"])
        .visible(false)
        .build();

    let title = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["title-2"])
        .build();
    let body = gtk::Label::builder()
        .xalign(0.0)
        .yalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["message-body"])
        .build();
    let link = gtk::Button::builder()
        .action_target(&0u64.to_variant())
        .action_name("app.open-url")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Start)
        .visible(false)
        .build();

    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    column.append(&sender);
    column.append(&emergency);
    column.append(&acked);
    column.append(&title);
    column.append(&body);
    column.append(&link);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(
            &adw::Clamp::builder()
                .maximum_size(760)
                .tightening_threshold(600)
                .child(&column)
                .build(),
        )
        .build();

    let placeholder = adw::StatusPage::builder()
        .icon_name("mail-unread-symbolic")
        .title("No Message Selected")
        .description("Pick a message, or use J and K to move through the list.")
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(&placeholder, Some("empty"));
    stack.add_named(&scroll, Some("message"));

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    (
        view,
        Detail {
            stack,
            avatar,
            app,
            time,
            priority,
            title,
            body,
            link,
            emergency,
            ack,
            acked,
            read_button,
            copy_button,
            delete_button,
            open_button,
        },
    )
}

fn primary_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let prefs = gio::Menu::new();
    prefs.append(Some("Do Not Disturb"), Some("app.dnd"));
    prefs.append(Some("Keep Running in Background"), Some("app.background"));
    prefs.append(Some("Start at Login"), Some("app.autostart"));
    menu.append_section(None, &prefs);
    let account = gio::Menu::new();
    account.append(Some("Sign In…"), Some("app.sign-in"));
    account.append(Some("Sign Out…"), Some("app.sign-out"));
    menu.append_section(None, &account);
    let about = gio::Menu::new();
    about.append(Some("Keyboard Shortcuts"), Some("app.shortcuts"));
    about.append(Some("About PushCenter"), Some("app.about"));
    about.append(Some("Quit"), Some("app.quit"));
    menu.append_section(None, &about);
    menu
}

pub fn show_shortcuts(parent: &adw::ApplicationWindow) {
    let ui = r#"<?xml version="1.0" encoding="UTF-8"?>
<interface>
  <object class="GtkShortcutsWindow" id="shortcuts">
    <property name="modal">1</property>
    <child>
      <object class="GtkShortcutsSection">
        <property name="section-name">main</property>
        <child>
          <object class="GtkShortcutsGroup">
            <property name="title">Messages</property>
            <child><object class="GtkShortcutsShortcut"><property name="title">Next message</property><property name="accelerator">j</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Previous message</property><property name="accelerator">k</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Toggle read</property><property name="accelerator">m</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Mark everything in view read</property><property name="accelerator">&lt;Shift&gt;m</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Open link</property><property name="accelerator">o</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Copy message</property><property name="accelerator">c</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Acknowledge emergency</property><property name="accelerator">a</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Delete from history</property><property name="accelerator">Delete</property></object></child>
          </object>
        </child>
        <child>
          <object class="GtkShortcutsGroup">
            <property name="title">General</property>
            <child><object class="GtkShortcutsShortcut"><property name="title">Search</property><property name="accelerator">&lt;Primary&gt;f slash</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Close window (keeps running)</property><property name="accelerator">&lt;Primary&gt;w</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Quit</property><property name="accelerator">&lt;Primary&gt;q</property></object></child>
            <child><object class="GtkShortcutsShortcut"><property name="title">Keyboard shortcuts</property><property name="accelerator">&lt;Primary&gt;question</property></object></child>
          </object>
        </child>
      </object>
    </child>
  </object>
</interface>"#;
    let builder = gtk::Builder::from_string(ui);
    if let Some(w) = builder.object::<gtk::ShortcutsWindow>("shortcuts") {
        w.set_transient_for(Some(parent));
        w.present();
    }
}

// ---------------------------------------------------------------- priorities

fn priority_class(p: i8) -> Option<&'static str> {
    match p {
        i8::MIN..=-1 => Some("priority-low"),
        0 => None,
        1 => Some("priority-high"),
        _ => Some("priority-emergency"),
    }
}

fn priority_badge(p: i8) -> Option<(&'static str, &'static str)> {
    match p {
        1 => Some(("High", "high")),
        2..=i8::MAX => Some(("Emergency", "emergency")),
        _ => None,
    }
}

fn priority_text(p: i8) -> Option<&'static str> {
    match p {
        i8::MIN..=-2 => Some("Lowest priority · no alert"),
        -1 => Some("Low priority · quiet"),
        0 => None,
        1 => Some("High priority"),
        _ => Some("Emergency priority"),
    }
}

// ---------------------------------------------------------------- time

fn zoned(ts: i64) -> Option<jiff::ZonedDateTime> {
    jiff::Timestamp::from_second(ts)
        .ok()
        .map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

fn day_key(ts: i64) -> Option<jiff::civil::Date> {
    zoned(ts).map(|z| z.date())
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn day_label(ts: i64) -> String {
    let today = jiff::ZonedDateTime::now().date();
    let Some(z) = zoned(ts) else {
        return String::new();
    };
    let d = z.date();
    if d == today {
        "Today".into()
    } else if today.yesterday().ok() == Some(d) {
        "Yesterday".into()
    } else if d.year() == today.year() {
        z.strftime("%A, %B %-d").to_string()
    } else {
        z.strftime("%A, %B %-d, %Y").to_string()
    }
}

fn short_time(ts: i64) -> String {
    let Some(z) = zoned(ts) else {
        return String::new();
    };
    let today = jiff::ZonedDateTime::now().date();
    if z.date() == today {
        z.strftime("%H:%M").to_string()
    } else if now_secs() - ts < 6 * 86_400 {
        z.strftime("%a %H:%M").to_string()
    } else if z.date().year() == today.year() {
        z.strftime("%b %-d").to_string()
    } else {
        z.strftime("%Y-%m-%d").to_string()
    }
}

fn long_time(ts: i64) -> String {
    zoned(ts)
        .map(|z| z.strftime("%A, %B %-d, %Y at %H:%M").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_markup_validates() {
        let m = markup::to_pango("see https://example.org/x?a=1&b=2 now", false);
        assert!(m.contains("<a href="));
        assert!(markup_is_valid(&m));
        let h = markup::to_pango("<b>x</b> <a href=\"https://a.io\">a</a>", true);
        assert!(markup_is_valid(&h));
        assert!(!markup_is_valid("<b>broken"));
    }
}
