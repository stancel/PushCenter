// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! First-run sign-in dialog: email and password, then a two-factor code if
//! Pushover asks for one, then device registration. The session secret and
//! device id go to the keyring; the password is cleared from the entry once
//! used and never stored.

use adw::prelude::*;
use gtk::glib;
use pushcenter_core::model::is_valid_device_name;
use pushcenter_core::secrets::{CredentialStore, KeyringStore};
use pushcenter_core::{ApiClient, LoginOutcome, Session};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tokio::runtime::Runtime;

struct Setup {
    dialog: adw::Dialog,
    stack: gtk::Stack,
    email: adw::EntryRow,
    password: adw::PasswordEntryRow,
    device: adw::EntryRow,
    code: adw::EntryRow,
    error: gtk::Label,
    sign_in: gtk::Button,
    verify: gtk::Button,
    spinner: gtk::Spinner,
    rt: Arc<Runtime>,
    api: ApiClient,
    /// Kept between steps so a 2FA retry or a device-name retry does not
    /// need the password again.
    pending: RefCell<Option<Pending>>,
    on_done: Box<dyn Fn(Session)>,
    /// Preview only: never contacts Pushover.
    demo: bool,
}

enum Pending {
    /// Waiting for a 2FA code.
    TwoFactor { email: String, password: String },
    /// Logged in; registering the device failed (e.g. name taken).
    Register { secret: String },
}

pub fn default_device_name() -> String {
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok()) // Windows
        .or_else(|| {
            // macOS
            std::process::Command::new("scutil")
                .args(["--get", "LocalHostName"])
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
        })
        .unwrap_or_default();
    let host: String = host
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let mut name = if host.is_empty() {
        "pushcenter".to_string()
    } else {
        format!("pushcenter-{host}")
    };
    name.truncate(25);
    name
}

pub fn show(
    parent: &impl IsA<gtk::Widget>,
    rt: Arc<Runtime>,
    api: ApiClient,
    demo: bool,
    on_done: impl Fn(Session) + 'static,
) {
    let dialog = adw::Dialog::builder()
        .title("Sign In")
        .content_width(440)
        .build();

    // Step 1: credentials.
    let intro = gtk::Label::builder()
        .label(
            "PushCenter registers this computer as a device on your Pushover account. \
             Pushover licenses these as desktop devices: a 30-day trial starts now, then a \
             Pushover for Desktop licence is needed.\n\nYour password is used once and not \
             stored. PushCenter is an unofficial client, not made by Pushover.",
        )
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    let email = adw::EntryRow::builder().title("Email").build();
    email.set_input_purpose(gtk::InputPurpose::Email);
    let password = adw::PasswordEntryRow::builder().title("Password").build();
    let device = adw::EntryRow::builder()
        .title("Device name")
        .text(default_device_name())
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&email);
    group.add(&password);
    group.add(&device);
    let sign_in = gtk::Button::builder()
        .label("Sign In")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Center)
        .build();
    let link = gtk::LinkButton::with_label(
        "https://pushover.net/signup",
        "No account? Create one at pushover.net",
    );
    let creds = vbox(&[
        intro.upcast_ref(),
        group.upcast_ref(),
        sign_in.upcast_ref(),
        link.upcast_ref(),
    ]);

    // Step 2: two-factor code.
    let code_intro = gtk::Label::builder()
        .label("Your account uses two-factor authentication. Enter the current code.")
        .wrap(true)
        .xalign(0.0)
        .build();
    let code = adw::EntryRow::builder().title("Two-factor code").build();
    code.set_input_purpose(gtk::InputPurpose::Digits);
    let code_group = adw::PreferencesGroup::new();
    code_group.add(&code);
    let verify = gtk::Button::builder()
        .label("Verify")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Center)
        .build();
    let twofa = vbox(&[
        code_intro.upcast_ref(),
        code_group.upcast_ref(),
        verify.upcast_ref(),
    ]);

    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::SlideLeft)
        .vhomogeneous(false)
        .build();
    stack.add_named(&creds, Some("creds"));
    stack.add_named(&twofa, Some("twofa"));

    let error = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .visible(false)
        .css_classes(["error"])
        .build();
    let spinner = gtk::Spinner::new();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    content.append(&stack);
    content.append(&error);
    content.append(&spinner);

    let header = adw::HeaderBar::new();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let setup = Rc::new(Setup {
        dialog: dialog.clone(),
        stack,
        email,
        password,
        device,
        code,
        error,
        sign_in: sign_in.clone(),
        verify: verify.clone(),
        spinner,
        rt,
        api,
        pending: RefCell::new(None),
        on_done: Box::new(on_done),
        demo,
    });

    for b in [&sign_in, &verify] {
        let s = Rc::downgrade(&setup);
        b.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                Setup::submit(&s);
            }
        });
    }
    for row in [
        setup.password.upcast_ref::<adw::EntryRow>(),
        &setup.code,
        &setup.device,
    ] {
        let s = Rc::downgrade(&setup);
        row.connect_entry_activated(move |_| {
            if let Some(s) = s.upgrade() {
                Setup::submit(&s);
            }
        });
    }
    // Everything above holds `setup` weakly; this keeps it alive until the
    // dialog closes, then lets it go (no reference cycle survives).
    let keep = RefCell::new(Some(setup.clone()));
    dialog.connect_closed(move |_| {
        keep.borrow_mut().take();
    });
    dialog.present(Some(parent));
    setup.email.grab_focus();
}

fn vbox(children: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    for c in children {
        b.append(*c);
    }
    b
}

impl Setup {
    fn busy(&self, on: bool) {
        self.spinner.set_spinning(on);
        self.sign_in.set_sensitive(!on);
        self.verify.set_sensitive(!on);
    }

    fn fail(&self, msg: &str) {
        self.busy(false);
        self.error.set_label(msg);
        self.error.set_visible(true);
    }

    fn submit(this: &Rc<Self>) {
        this.error.set_visible(false);
        if this.demo {
            this.fail("Demo mode: signing in is disabled. Run `pushcenter` without --demo.");
            return;
        }
        let device = this.device.text().trim().to_string();
        if !is_valid_device_name(&device) {
            this.fail("Device name must be 1–25 characters: letters, digits, _ or -.");
            return;
        }
        let step = this.pending.borrow_mut().take();
        let (email, password, twofa) = match step {
            Some(Pending::Register { secret }) => {
                Self::register(this, secret, device);
                return;
            }
            Some(Pending::TwoFactor { email, password }) => {
                let code = this.code.text().trim().to_string();
                if code.is_empty() {
                    *this.pending.borrow_mut() = Some(Pending::TwoFactor { email, password });
                    this.fail("Enter the code from your authenticator.");
                    return;
                }
                (email, password, Some(code))
            }
            None => {
                let email = this.email.text().trim().to_string();
                let password = this.password.text().to_string();
                if email.is_empty() || password.is_empty() {
                    this.fail("Enter your Pushover email and password.");
                    return;
                }
                (email, password, None)
            }
        };
        this.busy(true);
        let weak = Rc::downgrade(this);
        let api = this.api.clone();
        let rt = this.rt.clone();
        glib::spawn_future_local(async move {
            let (e2, p2, c2) = (email.clone(), password.clone(), twofa.clone());
            let result = rt
                .spawn(async move { api.login(&e2, &p2, c2.as_deref()).await })
                .await;
            let Some(this) = weak.upgrade() else { return };
            match result {
                Ok(Ok(LoginOutcome::LoggedIn { secret })) => {
                    this.password.set_text("");
                    Self::register(&this, secret, device);
                }
                Ok(Ok(LoginOutcome::TwoFactorRequired)) => {
                    *this.pending.borrow_mut() = Some(Pending::TwoFactor { email, password });
                    this.busy(false);
                    if twofa.is_some() {
                        this.fail("That code was not accepted. Try the current one.");
                    }
                    this.stack.set_visible_child_name("twofa");
                    this.code.set_text("");
                    this.code.grab_focus();
                }
                Ok(Err(e)) => {
                    if twofa.is_some() {
                        *this.pending.borrow_mut() = Some(Pending::TwoFactor { email, password });
                    }
                    this.fail(&e.to_string());
                }
                Err(e) => this.fail(&e.to_string()),
            }
        });
    }

    fn register(this: &Rc<Self>, secret: String, device: String) {
        this.busy(true);
        let weak = Rc::downgrade(this);
        let api = this.api.clone();
        let rt = this.rt.clone();
        glib::spawn_future_local(async move {
            let (s2, d2) = (secret.clone(), device.clone());
            let result = rt
                .spawn(async move {
                    let device_id = api.register_device(&s2, &d2).await?;
                    let session = Session {
                        secret: s2,
                        device_id,
                        device_name: d2,
                    };
                    KeyringStore::connect().await?.save(&session).await?;
                    Ok::<_, pushcenter_core::Error>(session)
                })
                .await;
            let Some(this) = weak.upgrade() else { return };
            match result {
                Ok(Ok(session)) => {
                    this.busy(false);
                    this.dialog.close();
                    (this.on_done)(session);
                }
                Ok(Err(e)) => {
                    // Signed in already; let the user fix the device name
                    // and retry without the password.
                    *this.pending.borrow_mut() = Some(Pending::Register { secret });
                    this.stack.set_visible_child_name("creds");
                    this.fail(&format!(
                        "Signed in, but registering the device failed: {e}"
                    ));
                    this.device.grab_focus();
                }
                Err(e) => this.fail(&e.to_string()),
            }
        });
    }
}
