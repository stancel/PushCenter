// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! The desktop app: one `AdwApplication` that owns the window, the panel
//! icon, desktop notifications and the receive engine.
//!
//! Threads: GTK runs on the main thread; the engine, keyring and HTTP calls
//! run on a Tokio runtime. Results come back to the main thread by awaiting
//! Tokio join handles inside `glib::spawn_future_local`, and engine events
//! arrive over a channel drained on the main loop. Widgets are only touched
//! on the main thread.
//!
//! Everything the user can do is a `GAction` on the application (`app.*`),
//! so window buttons, notification buttons, the menu and keyboard shortcuts
//! all go through the same code.

pub mod config;
pub mod demo;
pub mod install;
pub mod markup;
pub mod setup;
pub mod tray;
pub mod window;

use adw::prelude::*;
use gtk::{gio, glib};
use pushcenter_core::engine::{EngineConfig, SharedStore};
use pushcenter_core::icons::IconCache;
use pushcenter_core::secrets::{CredentialStore, KeyringStore};
use pushcenter_core::{ApiClient, Engine, EngineEvent, Message, Query, Session, StopReason, Store};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tray::{Conn, TrayCmd};
use url::Url;
use window::MainWindow;

pub const APP_ID: &str = "io.github.stancel.PushCenter";
const DEMO_APP_ID: &str = "io.github.stancel.PushCenter.Demo";
/// More new messages than this at once become one summary notification.
const BURST_LIMIT: usize = 3;

pub const UNOFFICIAL: &str =
    "An unofficial Pushover Open Client. Not released or supported by Pushover.";

pub struct Options {
    pub hidden: bool,
    pub demo: bool,
    pub db: Option<PathBuf>,
    pub api_base: Option<Url>,
    pub push_url: Option<String>,
}

/// Run the desktop app until it quits.
pub fn run(rt: Arc<Runtime>, opts: Options) -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(if opts.demo { DEMO_APP_ID } else { APP_ID })
        .flags(if opts.demo {
            gio::ApplicationFlags::NON_UNIQUE
        } else {
            gio::ApplicationFlags::empty()
        })
        .build();

    let pending: Rc<RefCell<Option<Options>>> = Rc::new(RefCell::new(Some(opts)));
    let ui_cell: Rc<OnceCell<Rc<Ui>>> = Rc::new(OnceCell::new());

    {
        let ui_cell = ui_cell.clone();
        app.connect_startup(move |app| {
            let Some(opts) = pending.borrow_mut().take() else {
                return;
            };
            match Ui::new(app, rt.clone(), opts) {
                Ok(ui) => {
                    ui.startup();
                    let _ = ui_cell.set(ui);
                }
                Err(e) => {
                    eprintln!("pushcenter: {e:#}");
                    app.quit();
                }
            }
        });
    }
    app.connect_activate(move |_| {
        if let Some(ui) = ui_cell.get() {
            ui.activate();
        }
    });
    // GTK must not see our command-line flags; clap already handled them.
    app.run_with_args::<&str>(&[])
}

pub struct Ui {
    app: adw::Application,
    rt: Arc<Runtime>,
    api: ApiClient,
    store: SharedStore,
    icons: Option<IconCache>,
    settings: RefCell<config::Settings>,
    demo: bool,
    push_url: Option<String>,
    start_hidden: Cell<bool>,
    window: OnceCell<Rc<MainWindow>>,
    session: RefCell<Option<Session>>,
    engine: RefCell<Option<Arc<Engine>>>,
    engine_task: RefCell<Option<tokio::task::AbortHandle>>,
    conn: Cell<Conn>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    tray: RefCell<Option<tray::Handle>>,
    alerts_open: RefCell<HashSet<String>>,
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
}

impl Ui {
    fn new(app: &adw::Application, rt: Arc<Runtime>, opts: Options) -> anyhow::Result<Rc<Self>> {
        let api = match &opts.api_base {
            Some(base) => ApiClient::with_base(base.clone())?,
            None => ApiClient::new()?,
        };
        let store = if opts.demo {
            let mut s = Store::open_in_memory()?;
            demo::fill(&mut s)?;
            s
        } else {
            let path = opts
                .db
                .clone()
                .or_else(Store::default_path)
                .ok_or_else(|| anyhow::anyhow!("cannot find a data directory; pass --db"))?;
            Store::open(&path)?
        };
        let icons = (!opts.demo)
            .then(IconCache::default_dir)
            .flatten()
            .map(|dir| IconCache::new(dir, api.clone()));
        Ok(Rc::new(Self {
            app: app.clone(),
            rt,
            api,
            store: Arc::new(Mutex::new(store)),
            icons,
            settings: RefCell::new(config::Settings::load()),
            demo: opts.demo,
            push_url: opts.push_url,
            start_hidden: Cell::new(opts.hidden),
            window: OnceCell::new(),
            session: RefCell::new(None),
            engine: RefCell::new(None),
            engine_task: RefCell::new(None),
            conn: Cell::new(Conn::Connecting),
            tray: RefCell::new(None),
            alerts_open: RefCell::new(HashSet::new()),
            hold: RefCell::new(None),
        }))
    }

    fn win(&self) -> &Rc<MainWindow> {
        self.window.get().expect("window built at startup")
    }

    // ------------------------------------------------------------ startup

    fn startup(self: &Rc<Self>) {
        load_css();
        install::register_icon_with_gtk();
        // Linux desktops find apps (and allow their notifications) through
        // XDG launcher entries; packaged installs already ship one.
        if cfg!(target_os = "linux") && !self.demo {
            install::ensure_desktop_integration();
        }
        gtk::Window::set_default_icon_name(APP_ID);
        self.add_actions();
        self.app.set_accels_for_action("app.quit", &["<Primary>q"]);
        self.app
            .set_accels_for_action("app.shortcuts", &["<Primary>question"]);
        self.app
            .set_accels_for_action("window.close", &["<Primary>w"]);

        let icon_dir = self.icons.as_ref().map(|c| c.dir().to_path_buf());
        let win = MainWindow::new(&self.app, self.store.clone(), icon_dir, self.demo);
        {
            let weak = Rc::downgrade(self);
            win.window.connect_close_request(move |w| {
                let Some(ui) = weak.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                if ui.settings.borrow().run_in_background {
                    w.set_visible(false);
                    glib::Propagation::Stop
                } else {
                    ui.app.quit();
                    glib::Propagation::Proceed
                }
            });
        }
        let _ = self.window.set(win);

        // Keep running with no window open (tray and notifications).
        *self.hold.borrow_mut() = Some(self.app.hold());

        if self.demo {
            self.set_conn(Conn::Connected, Some("Demo mode · sample data, no account"));
            self.refresh();
            return;
        }
        self.start_tray();
        self.refresh();
        self.load_session();
    }

    fn activate(self: &Rc<Self>) {
        if self.start_hidden.replace(false) {
            return;
        }
        self.win().window.present();
    }

    fn load_session(self: &Rc<Self>) {
        self.set_conn(Conn::Connecting, None);
        let weak = Rc::downgrade(self);
        let rt = self.rt.clone();
        glib::spawn_future_local(async move {
            let result = rt
                .spawn(async {
                    let k = KeyringStore::connect().await?;
                    k.load().await
                })
                .await;
            let Some(ui) = weak.upgrade() else { return };
            match result {
                Ok(Ok(Some(session))) => ui.start_engine(session),
                Ok(Ok(None)) => {
                    ui.signed_out(
                        "Sign in to your Pushover account to start receiving notifications.",
                    );
                    if ui.win().window.is_visible() {
                        ui.show_setup();
                    }
                }
                Ok(Err(e)) => ui.signed_out(&format!("Cannot read the keyring: {e}")),
                Err(e) => ui.signed_out(&format!("Startup failed: {e}")),
            }
        });
    }

    // ------------------------------------------------------------ engine

    fn start_engine(self: &Rc<Self>, session: Session) {
        self.stop_engine();
        *self.session.borrow_mut() = Some(session.clone());
        self.update_sign_actions();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut config = EngineConfig::default();
        if let Some(url) = &self.push_url {
            config.push_url = url.clone();
        }
        let mut engine = Engine::new(self.api.clone(), self.store.clone(), session, config, tx);
        if let Some(cache) = &self.icons {
            engine = engine.with_icon_cache(cache.clone());
        }
        let engine = Arc::new(engine);
        let task = self.rt.spawn({
            let engine = engine.clone();
            async move { engine.run().await }
        });
        *self.engine_task.borrow_mut() = Some(task.abort_handle());
        *self.engine.borrow_mut() = Some(engine);
        self.set_conn(Conn::Connecting, None);
        self.win().set_banner(None, None);

        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(event) = rx.recv().await {
                let Some(ui) = weak.upgrade() else { break };
                ui.on_event(event);
            }
        });
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // Err means it was aborted on purpose (sign-out, restart).
            if let Ok(reason) = task.await
                && let Some(ui) = weak.upgrade()
            {
                ui.on_stopped(reason);
            }
        });
    }

    fn stop_engine(&self) {
        if let Some(task) = self.engine_task.borrow_mut().take() {
            task.abort();
        }
        self.engine.borrow_mut().take();
    }

    fn on_event(self: &Rc<Self>, event: EngineEvent) {
        match event {
            EngineEvent::Connected => self.set_conn(Conn::Connected, None),
            EngineEvent::Disconnected { reason, retry_in } => {
                tracing::warn!("{reason}");
                let secs = retry_in.as_secs().max(1);
                self.set_conn(
                    Conn::Offline,
                    Some(&format!("Offline · retrying in {secs}s")),
                );
            }
            EngineEvent::CaughtUp(msgs) => {
                self.refresh();
                if msgs.len() == 1 {
                    self.win().toast("1 message was waiting");
                } else {
                    self.win()
                        .toast(&format!("{} messages were waiting", msgs.len()));
                }
                for m in msgs.iter().filter(|m| m.needs_ack()) {
                    self.alert_emergency(m);
                }
            }
            EngineEvent::NewMessages(msgs) => {
                self.refresh();
                self.notify(&msgs);
                for m in msgs.iter().filter(|m| m.needs_ack()) {
                    self.alert_emergency(m);
                }
            }
        }
    }

    fn on_stopped(self: &Rc<Self>, reason: StopReason) {
        self.engine.borrow_mut().take();
        self.engine_task.borrow_mut().take();
        match reason {
            StopReason::SessionInvalid => {
                self.signed_out("Pushover no longer accepts this sign-in. Sign in again.")
            }
            StopReason::PermanentError => self.signed_out(
                "Pushover stopped this device (often an expired Desktop licence or a disabled \
                 device). Check pushover.net, then sign in again.",
            ),
            StopReason::LoggedInElsewhere => {
                self.set_conn(Conn::SignedOut, Some("Disconnected"));
                self.win().set_banner(
                    Some(
                        "This device connected from somewhere else (is `pushcenter listen` \
                         running?), which closed this connection.",
                    ),
                    Some(("Reconnect", "app.reconnect")),
                );
            }
            StopReason::Fatal(e) => {
                self.set_conn(Conn::SignedOut, Some("Stopped"));
                self.win().set_banner(
                    Some(&format!("Stopped: {e}")),
                    Some(("Retry", "app.reconnect")),
                );
            }
        }
    }

    fn signed_out(self: &Rc<Self>, text: &str) {
        self.set_conn(Conn::SignedOut, None);
        self.win()
            .set_banner(Some(text), Some(("Sign In", "app.sign-in")));
        self.update_sign_actions();
    }

    fn set_conn(&self, conn: Conn, detail: Option<&str>) {
        self.conn.set(conn);
        if let Some(w) = self.window.get() {
            w.set_status(detail.unwrap_or(conn.describe()));
        }
        self.update_tray();
    }

    // ------------------------------------------------------------ refresh

    fn refresh(&self) {
        if let Some(w) = self.window.get() {
            w.refresh();
        }
        self.update_tray();
    }

    fn update_tray(&self) {
        #[cfg(target_os = "linux")]
        {
            let Some(handle) = self.tray.borrow().clone() else {
                return;
            };
            let (unread, recent) = {
                let store = self.store.lock().expect("store poisoned");
                let unread = store.unread_count().unwrap_or(0);
                let recent = store
                    .list(&Query {
                        unread_only: true,
                        limit: 5,
                        ..Default::default()
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .map(|m| {
                        let label = format!("{}: {}", m.message.app, m.message.display_title());
                        (m.message.id, truncate(&label, 60))
                    })
                    .collect::<Vec<_>>();
                (unread, recent)
            };
            let dnd = self.settings.borrow().do_not_disturb;
            let conn = self.conn.get();
            self.rt.spawn(async move {
                handle
                    .update(move |t| {
                        t.unread = unread;
                        t.recent = recent;
                        t.dnd = dnd;
                        t.conn = conn;
                    })
                    .await;
            });
        }
    }

    fn start_tray(self: &Rc<Self>) {
        #[cfg(target_os = "linux")]
        {
            let (tx, rx) = async_channel::unbounded::<TrayCmd>();
            let tray = tray::PcTray::new(tx, self.settings.borrow().do_not_disturb);
            let weak = Rc::downgrade(self);
            let rt = self.rt.clone();
            glib::spawn_future_local(async move {
                use ksni::TrayMethods;
                // A Flatpak sandbox may not own the per-process D-Bus name
                // a StatusNotifierItem normally registers.
                let sandboxed = config::in_flatpak();
                let spawned = rt
                    .spawn(async move { tray.disable_dbus_name(sandboxed).spawn().await })
                    .await;
                match spawned {
                    Ok(Ok(handle)) => {
                        if let Some(ui) = weak.upgrade() {
                            *ui.tray.borrow_mut() = Some(handle);
                            ui.update_tray();
                        }
                    }
                    Ok(Err(e)) => tracing::warn!(
                        "no panel icon ({e}); install/enable the AppIndicator extension to get one"
                    ),
                    Err(e) => tracing::warn!("panel icon task failed: {e}"),
                }
            });
            let weak = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                while let Ok(cmd) = rx.recv().await {
                    let Some(ui) = weak.upgrade() else { break };
                    ui.on_tray(cmd);
                }
            });
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn on_tray(self: &Rc<Self>, cmd: TrayCmd) {
        let window = &self.win().window;
        match cmd {
            TrayCmd::ToggleWindow => {
                if window.is_visible() && window.is_active() {
                    window.set_visible(false);
                } else {
                    window.present();
                }
            }
            TrayCmd::ShowWindow => window.present(),
            TrayCmd::ShowMessage(id) => self.show_message(id),
            TrayCmd::MarkAllRead => self.mark_all_read(None),
            TrayCmd::SetDnd(on) => {
                if let Some(a) = self.app.lookup_action("dnd") {
                    a.change_state(&on.to_variant());
                }
            }
            TrayCmd::Quit => self.app.quit(),
        }
    }

    // ------------------------------------------------------------ notifications

    fn notify(&self, msgs: &[Message]) {
        if self.demo {
            return;
        }
        let dnd = self.settings.borrow().do_not_disturb;
        let (urgent, normal): (Vec<&Message>, Vec<&Message>) = msgs
            .iter()
            .filter(|m| m.priority > -2)
            .partition(|m| m.priority >= pushcenter_core::model::PRIORITY_EMERGENCY);
        // Emergencies always alert, even in Do Not Disturb.
        for m in urgent {
            self.send_notification(m);
        }
        if dnd {
            return;
        }
        if normal.len() > BURST_LIMIT {
            let n = gio::Notification::new(&format!("{} new messages", normal.len()));
            let lines: Vec<String> = normal
                .iter()
                .take(BURST_LIMIT)
                .map(|m| format!("{}: {}", m.app, m.display_title()))
                .collect();
            n.set_body(Some(&format!("{}\n…", lines.join("\n"))));
            n.set_icon(&gio::ThemedIcon::new(APP_ID));
            n.set_default_action("app.show-window");
            n.add_button("Mark All Read", "app.mark-all-read");
            self.app.send_notification(Some("burst"), &n);
        } else {
            for m in normal {
                self.send_notification(m);
            }
        }
    }

    fn send_notification(&self, m: &Message) {
        let n = gio::Notification::new(m.display_title());
        let body = markup::to_plain(&m.message, m.html);
        let body = if m.title.is_some() && !m.app.is_empty() {
            format!("{} · {}", m.app, body)
        } else {
            body
        };
        n.set_body(Some(&truncate(&body, 400)));
        n.set_priority(match m.priority {
            i8::MIN..=-1 => gio::NotificationPriority::Low,
            0 => gio::NotificationPriority::Normal,
            1 => gio::NotificationPriority::High,
            _ => gio::NotificationPriority::Urgent,
        });
        match m
            .icon
            .as_deref()
            .and_then(|i| self.icons.as_ref().and_then(|c| c.cached(i)))
        {
            Some(path) => n.set_icon(&gio::FileIcon::new(&gio::File::for_path(path))),
            None => n.set_icon(&gio::ThemedIcon::new(APP_ID)),
        }
        let id = m.id.to_variant();
        n.set_default_action_and_target_value("app.show-message", Some(&id));
        if m.needs_ack() {
            n.add_button_with_target_value("Acknowledge", "app.ack", Some(&id));
        }
        if m.url.is_some() {
            n.add_button_with_target_value("Open Link", "app.open-url", Some(&id));
        }
        n.add_button_with_target_value("Mark Read", "app.mark-read", Some(&id));
        self.app.send_notification(Some(&notification_id(m.id)), &n);
    }

    fn withdraw(&self, id: u64) {
        self.app.withdraw_notification(&notification_id(id));
    }

    fn alert_emergency(self: &Rc<Self>, m: &Message) {
        let Some(receipt) = m.receipt.clone() else {
            return;
        };
        if !self.alerts_open.borrow_mut().insert(receipt.clone()) {
            return; // already showing one for this alert
        }
        let win = self.win();
        win.window.present();
        let dialog = adw::AlertDialog::new(
            Some(&format!("Emergency: {}", m.display_title())),
            Some(&format!(
                "{}\n\n{}\n\nAcknowledging stops this alert on all your devices.",
                m.app,
                truncate(&markup::to_plain(&m.message, m.html), 600)
            )),
        );
        dialog.add_responses(&[("later", "_Later"), ("ack", "_Acknowledge")]);
        dialog.set_response_appearance("ack", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("ack"));
        dialog.set_close_response("later");
        let weak = Rc::downgrade(self);
        let id = m.id;
        dialog.connect_response(None, move |_, response| {
            let Some(ui) = weak.upgrade() else { return };
            ui.alerts_open.borrow_mut().remove(&receipt);
            if response == "ack" {
                ui.acknowledge(id);
            }
        });
        dialog.present(Some(&win.window));
    }

    // ------------------------------------------------------------ message actions

    fn show_message(&self, id: u64) {
        let win = self.win();
        win.window.present();
        win.show_message(id);
    }

    fn message_opened(&self, id: u64) {
        let changed = self
            .store
            .lock()
            .expect("store poisoned")
            .get(id)
            .ok()
            .flatten()
            .is_some_and(|m| !m.read);
        if changed {
            self.set_read(id, true);
        }
    }

    fn set_read(&self, id: u64, read: bool) {
        let ok = self
            .store
            .lock()
            .expect("store poisoned")
            .set_read(id, read);
        if let Err(e) = ok {
            self.win().toast(&format!("Could not update: {e}"));
            return;
        }
        if read {
            self.withdraw(id);
        }
        self.win().update_read_state(id, read);
        self.update_tray();
    }

    fn mark_all_read(&self, aid: Option<u64>) {
        let ids: Vec<u64> = {
            let store = self.store.lock().expect("store poisoned");
            let ids = store
                .list(&Query {
                    unread_only: true,
                    aid,
                    limit: 10_000,
                    ..Default::default()
                })
                .unwrap_or_default()
                .into_iter()
                .map(|m| m.message.id)
                .collect();
            if let Err(e) = store.mark_all_read(aid) {
                drop(store);
                self.win().toast(&format!("Could not update: {e}"));
                return;
            }
            ids
        };
        for id in &ids {
            self.withdraw(*id);
        }
        self.app.withdraw_notification("burst");
        self.refresh();
        if !ids.is_empty() {
            self.win().toast(&format!("Marked {} read", ids.len()));
        }
    }

    fn delete_message(&self, id: u64) {
        let r = self.store.lock().expect("store poisoned").delete(id);
        match r {
            Ok(_) => {
                self.withdraw(id);
                self.win().forget_selection(id);
                self.refresh();
                self.win().toast("Deleted from history");
            }
            Err(e) => self.win().toast(&format!("Could not delete: {e}")),
        }
    }

    fn open_url(&self, id: u64) {
        let url = self
            .store
            .lock()
            .expect("store poisoned")
            .get(id)
            .ok()
            .flatten()
            .and_then(|m| m.message.url);
        if let Some(url) = url {
            let launcher = gtk::UriLauncher::new(&url);
            launcher.launch(Some(&self.win().window), None::<&gio::Cancellable>, |r| {
                if let Err(e) = r {
                    tracing::warn!("could not open link: {e}");
                }
            });
            self.message_opened(id);
        }
    }

    fn copy_message(&self, id: u64) {
        let Some(m) = self
            .store
            .lock()
            .expect("store poisoned")
            .get(id)
            .ok()
            .flatten()
        else {
            return;
        };
        let m = m.message;
        let mut text = String::new();
        if let Some(t) = &m.title {
            text.push_str(t);
            text.push_str("\n\n");
        }
        text.push_str(&markup::to_plain(&m.message, m.html));
        if let Some(u) = &m.url {
            text.push_str("\n\n");
            text.push_str(u);
        }
        self.win().window.clipboard().set_text(&text);
        self.win().toast("Copied");
    }

    fn acknowledge(self: &Rc<Self>, id: u64) {
        if self.demo {
            let _ = self.store.lock().expect("store poisoned").set_acked(id);
            self.refresh();
            self.win().toast("Acknowledged (demo)");
            return;
        }
        let Some(engine) = self.engine.borrow().clone() else {
            self.win().toast("Not connected; sign in to acknowledge");
            return;
        };
        let weak = Rc::downgrade(self);
        let rt = self.rt.clone();
        glib::spawn_future_local(async move {
            let result = rt.spawn(async move { engine.acknowledge(id).await }).await;
            let Some(ui) = weak.upgrade() else { return };
            match result {
                Ok(Ok(())) => {
                    ui.withdraw(id);
                    ui.refresh();
                    ui.win().toast("Acknowledged on all devices");
                }
                Ok(Err(e)) => ui.win().toast(&format!("Could not acknowledge: {e}")),
                Err(e) => ui.win().toast(&format!("Could not acknowledge: {e}")),
            }
        });
    }

    // ------------------------------------------------------------ sign in / out

    fn show_setup(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        setup::show(
            &self.win().window,
            self.rt.clone(),
            self.api.clone(),
            self.demo,
            move |session| {
                let Some(ui) = weak.upgrade() else { return };
                let name = session.device_name.clone();
                ui.start_engine(session);
                ui.win().toast(&format!("Signed in as device “{name}”"));
            },
        );
    }

    fn confirm_sign_out(self: &Rc<Self>) {
        let device = self
            .session
            .borrow()
            .as_ref()
            .map(|s| s.device_name.clone())
            .unwrap_or_default();
        let dialog = adw::AlertDialog::new(
            Some("Sign Out?"),
            Some(&format!(
                "The sign-in is removed from this computer. The device “{device}” stays on your \
                 Pushover account (delete it on pushover.net if you no longer want it). Message \
                 history is kept."
            )),
        );
        dialog.add_responses(&[("cancel", "_Cancel"), ("out", "_Sign Out")]);
        dialog.set_response_appearance("out", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if response != "out" {
                return;
            }
            let Some(ui) = weak.upgrade() else { return };
            ui.stop_engine();
            ui.session.borrow_mut().take();
            let rt = ui.rt.clone();
            let weak = Rc::downgrade(&ui);
            glib::spawn_future_local(async move {
                let r = rt
                    .spawn(async {
                        let k = KeyringStore::connect().await?;
                        k.clear().await
                    })
                    .await;
                let Some(ui) = weak.upgrade() else { return };
                if let Ok(Err(e)) = r {
                    ui.win().toast(&format!("Could not clear the keyring: {e}"));
                }
                ui.signed_out("Signed out. Sign in to receive notifications again.");
            });
        });
        dialog.present(Some(&self.win().window));
    }

    fn update_sign_actions(&self) {
        let signed_in = self.session.borrow().is_some();
        let set = |name: &str, on: bool| {
            if let Some(a) = self.app.lookup_action(name)
                && let Ok(a) = a.downcast::<gio::SimpleAction>()
            {
                a.set_enabled(on);
            }
        };
        set("sign-out", signed_in && !self.demo);
        set("sign-in", true); // demo: preview only, submitting is blocked
        set("reconnect", signed_in && !self.demo);
    }

    // ------------------------------------------------------------ actions

    fn add_actions(self: &Rc<Self>) {
        let u64_ty = u64::static_variant_type();

        // Actions taking a message id.
        type IdHandler = fn(&Rc<Ui>, u64);
        let with_id: [(&str, IdHandler); 8] = [
            ("show-message", |ui, id| ui.show_message(id)),
            ("message-opened", |ui, id| ui.message_opened(id)),
            ("mark-read", |ui, id| ui.set_read(id, true)),
            ("toggle-read", |ui, id| {
                let read = ui
                    .store
                    .lock()
                    .expect("store poisoned")
                    .get(id)
                    .ok()
                    .flatten()
                    .is_some_and(|m| m.read);
                ui.set_read(id, !read);
            }),
            ("delete-message", |ui, id| ui.delete_message(id)),
            ("open-url", |ui, id| ui.open_url(id)),
            ("copy-message", |ui, id| ui.copy_message(id)),
            ("ack", |ui, id| ui.acknowledge(id)),
        ];
        for (name, handler) in with_id {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, Some(&u64_ty));
            action.connect_activate(move |_, param| {
                if let (Some(ui), Some(id)) = (weak.upgrade(), param.and_then(|p| p.get::<u64>())) {
                    handler(&ui, id);
                }
            });
            self.app.add_action(&action);
        }
        {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new("mark-app-read", Some(&u64_ty));
            action.connect_activate(move |_, param| {
                if let (Some(ui), Some(aid)) = (weak.upgrade(), param.and_then(|p| p.get::<u64>()))
                {
                    ui.mark_all_read(Some(aid));
                }
            });
            self.app.add_action(&action);
        }

        // Plain actions.
        type Handler = fn(&Rc<Ui>);
        let plain: [(&str, Handler); 8] = [
            ("show-window", |ui| ui.win().window.present()),
            ("mark-all-read", |ui| ui.mark_all_read(None)),
            ("sign-in", |ui| {
                ui.win().window.present();
                ui.show_setup();
            }),
            ("sign-out", |ui| ui.confirm_sign_out()),
            ("reconnect", |ui| {
                if let Some(s) = ui.session.borrow().clone() {
                    ui.start_engine(s);
                }
            }),
            ("about", |ui| ui.show_about()),
            ("shortcuts", |ui| window::show_shortcuts(&ui.win().window)),
            ("quit", |ui| ui.app.quit()),
        ];
        for (name, handler) in plain {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(ui) = weak.upgrade() {
                    handler(&ui);
                }
            });
            self.app.add_action(&action);
        }

        // Toggles.
        let settings = self.settings.borrow().clone();
        self.add_toggle("dnd", settings.do_not_disturb, |ui, on| {
            ui.settings.borrow_mut().do_not_disturb = on;
            ui.settings.borrow().save();
            ui.update_tray();
            ui.win().toast(if on {
                "Do Not Disturb on: only emergencies pop up"
            } else {
                "Do Not Disturb off"
            });
        });
        self.add_toggle("background", settings.run_in_background, |ui, on| {
            ui.settings.borrow_mut().run_in_background = on;
            ui.settings.borrow().save();
        });
        self.add_toggle(
            "autostart",
            config::autostart_enabled(&settings),
            |ui, on| {
                ui.settings.borrow_mut().autostart = on;
                ui.settings.borrow().save();
                if let Err(e) = config::set_autostart(on) {
                    ui.win()
                        .toast(&format!("Could not change Start at Login: {e}"));
                }
            },
        );
        // Start at Login writes an XDG autostart entry: Linux only for now.
        if !cfg!(target_os = "linux")
            && let Some(a) = self.app.lookup_action("autostart")
            && let Ok(a) = a.downcast::<gio::SimpleAction>()
        {
            a.set_enabled(false);
        }
        if self.demo {
            for name in ["autostart", "dnd", "background"] {
                if let Some(a) = self.app.lookup_action(name)
                    && let Ok(a) = a.downcast::<gio::SimpleAction>()
                {
                    a.set_enabled(false);
                }
            }
        }
        self.update_sign_actions();
    }

    fn add_toggle(self: &Rc<Self>, name: &str, initial: bool, on_change: fn(&Rc<Ui>, bool)) {
        let action = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
        let weak = Rc::downgrade(self);
        action.connect_change_state(move |action, value| {
            let Some(on) = value.and_then(|v| v.get::<bool>()) else {
                return;
            };
            action.set_state(&on.to_variant());
            if let Some(ui) = weak.upgrade() {
                on_change(&ui, on);
            }
        });
        action.connect_activate(|action, _| {
            let on = action
                .state()
                .and_then(|s| s.get::<bool>())
                .unwrap_or(false);
            action.change_state(&(!on).to_variant());
        });
        self.app.add_action(&action);
    }

    fn show_about(&self) {
        let about = adw::AboutDialog::builder()
            .application_name("PushCenter")
            .application_icon(APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .developer_name("Brad Stancel")
            .developers(["Brad Stancel"])
            .copyright("© 2026 Brad Stancel")
            .license_type(gtk::License::Gpl30)
            .website("https://github.com/stancel/PushCenter")
            .issue_url("https://github.com/stancel/PushCenter/issues")
            .comments(format!(
                "Desktop push notifications: read, search and dismiss your Pushover \
                 messages without reaching for your phone.\n\n{UNOFFICIAL} Pushover is a \
                 trademark of Pushover, LLC. Create an account and buy a Pushover for Desktop \
                 licence at pushover.net."
            ))
            .build();
        about.present(Some(&self.win().window));
    }
}

fn notification_id(id: u64) -> String {
    format!("msg-{id}")
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../../data/style.css"));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdefghijk", 5), "abcd…");
    }

    #[test]
    fn unofficial_statement() {
        assert!(UNOFFICIAL.contains("unofficial Pushover Open Client"));
    }
}
