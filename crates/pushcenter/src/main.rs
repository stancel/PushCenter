// PushCenter – Desktop Push Notifications
// An unofficial Pushover Open Client. Not released or supported by Pushover.
//
// Copyright (C) 2026 Brad Stancel
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! Entry point. With no subcommand it starts the desktop app (`gui`);
//! subcommands are a command-line client on the same `pushcenter-core`.

// Release builds on Windows are GUI programs (no console window when
// started from the Start menu); see `attach_parent_console` for the CLI.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod gui;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use pushcenter_core::engine::{EngineConfig, SharedStore};
use pushcenter_core::model::is_valid_device_name;
use pushcenter_core::secrets::{CredentialStore, KeyringStore};
use pushcenter_core::{
    ApiClient, Engine, EngineEvent, LoginOutcome, Message, Query, Session, StopReason, Store,
    StoredMessage,
};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use url::Url;

const BANNER: &str = "PushCenter – Desktop Push Notifications\n\
    An unofficial Pushover Open Client. Not released or supported by Pushover.";

#[derive(Parser)]
#[command(name = "pushcenter", version, about = BANNER, long_about = None)]
struct Cli {
    /// Message database (default: ~/.local/share/pushcenter/messages.db).
    #[arg(long, global = true, env = "PUSHCENTER_DB")]
    db: Option<PathBuf>,

    /// API base URL, for testing against a mock server.
    #[arg(long, global = true, env = "PUSHCENTER_API_BASE", hide = true)]
    api_base: Option<Url>,

    /// WebSocket URL, for testing against a mock server.
    #[arg(long, global = true, env = "PUSHCENTER_PUSH_URL", hide = true)]
    push_url: Option<String>,

    /// Start the desktop app without showing its window (panel icon and
    /// notifications only), e.g. at login.
    #[arg(long)]
    hidden: bool,

    /// Start the desktop app with made-up sample messages and no account.
    #[arg(long)]
    demo: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Sign in to Pushover and register this computer as a device.
    Login {
        /// Device name shown on pushover.net (A-Z a-z 0-9 _ -, max 25).
        #[arg(long)]
        device_name: Option<String>,
        /// Skip the licence confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Forget the stored session on this computer.
    Logout,
    /// Show sign-in state and unread count.
    Status,
    /// Stay connected and print messages as they arrive.
    Listen,
    /// Download waiting messages once, then exit.
    Sync,
    /// List messages, newest first.
    List {
        #[arg(long)]
        unread: bool,
        /// Only this application id (see `apps`).
        #[arg(long)]
        app: Option<u64>,
        /// Text to look for in title, message or app name.
        #[arg(long, short)]
        search: Option<String>,
        #[arg(long, short = 'n', default_value_t = 20)]
        limit: usize,
    },
    /// Sending applications with unread counts.
    Apps,
    /// Show one message in full and mark it read.
    Show { id: u64 },
    /// Mark messages read on this computer (Pushover cannot sync read state).
    Read {
        ids: Vec<u64>,
        /// Mark everything read.
        #[arg(long, conflicts_with = "ids")]
        all: bool,
    },
    /// Mark a message unread again.
    Unread { id: u64 },
    /// Acknowledge an emergency-priority message on every device.
    Ack { id: u64 },
}

fn main() -> ExitCode {
    // Both must run before any other thread exists.
    #[cfg(windows)]
    attach_parent_console();
    #[cfg(any(windows, target_os = "macos"))]
    bundle_env();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,pushcenter=info,pushcenter_core=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("pushcenter-rt")
        .build()
    {
        Ok(rt) => Arc::new(rt),
        Err(e) => {
            eprintln!("pushcenter: cannot start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    if cli.command.is_none() {
        let code = gui::run(
            rt,
            gui::Options {
                hidden: cli.hidden,
                demo: cli.demo,
                db: cli.db,
                api_base: cli.api_base,
                push_url: cli.push_url,
            },
        );
        return ExitCode::from(code.get() as u8);
    }

    match rt.block_on(run(cli)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("pushcenter: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// A GUI-subsystem program has no console; when started from one (to use
/// a subcommand), borrow the parent's so output shows up there.
#[cfg(windows)]
fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: plain Win32 call with a constant argument; failure (no
    // parent console) is harmless and ignored.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Self-contained Windows and macOS builds carry GTK's data files (icons,
/// settings schemas, image loaders) inside the app:
///
/// - Windows: `<install dir>\bin\pushcenter.exe` with `share\` and `lib\`
///   beside `bin\`;
/// - macOS: `PushCenter.app/Contents/MacOS/pushcenter` with `share/` and
///   `lib/` under `Contents/Resources/`.
///
/// Point GTK at them. The image-loader list must name loaders by absolute
/// path, so the bundle ships it as a template with `@RESOURCES@` in place
/// of the install location, filled in here.
#[cfg(any(windows, target_os = "macos"))]
fn bundle_env() {
    let Some(resources) = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.parent()?;
        Some(if cfg!(target_os = "macos") {
            dir.join("Resources")
        } else {
            dir.to_path_buf()
        })
    }) else {
        return;
    };
    let share = resources.join("share");
    if !share.join("glib-2.0").is_dir() {
        return; // not a bundle (e.g. `cargo run`): use the system GTK
    }
    let template = resources.join("lib/gdk-pixbuf-2.0/2.10.0/loaders.cache.in");
    let loaders = std::fs::read_to_string(&template).ok().and_then(|t| {
        let root = resources.to_string_lossy().replace('\\', "/");
        let out = std::env::temp_dir().join("pushcenter-pixbuf-loaders.cache");
        std::fs::write(&out, t.replace("@RESOURCES@", &root)).ok()?;
        Some(out)
    });
    // SAFETY: called first thing in `main`, before any other thread exists.
    unsafe {
        std::env::set_var("XDG_DATA_DIRS", &share);
        std::env::set_var(
            "GSETTINGS_SCHEMA_DIR",
            share.join("glib-2.0").join("schemas"),
        );
        if let Some(cache) = loaders {
            std::env::set_var("GDK_PIXBUF_MODULE_FILE", cache);
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode> {
    let Some(command) = &cli.command else {
        unreachable!("no subcommand starts the desktop app");
    };
    match command {
        Command::Login { device_name, yes } => login(&cli, device_name.clone(), *yes).await,
        Command::Logout => logout().await,
        Command::Status => status(&cli).await,
        Command::Listen => listen(&cli).await,
        Command::Sync => sync_once(&cli).await,
        Command::List {
            unread,
            app,
            search,
            limit,
        } => {
            let store = open_store(&cli)?;
            let q = Query {
                unread_only: *unread,
                aid: *app,
                search: search.clone(),
                limit: *limit,
                ..Default::default()
            };
            let rows = store.list(&q)?;
            if rows.is_empty() {
                println!("No messages.");
            }
            for m in rows {
                println!("{}", list_line(&m));
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Apps => {
            let store = open_store(&cli)?;
            for a in store.apps()? {
                println!(
                    "{:>20}  {:>4} unread / {:>5}  {}",
                    a.aid, a.unread, a.total, a.app
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Show { id } => {
            let store = open_store(&cli)?;
            let m = store
                .get(*id)?
                .ok_or_else(|| anyhow!("no message with id {id}"))?;
            print_full(&m);
            store.set_read(*id, true)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Read { ids, all } => {
            let store = open_store(&cli)?;
            if *all {
                println!("Marked {} message(s) read.", store.mark_all_read(None)?);
            } else if ids.is_empty() {
                bail!("give message ids, or --all");
            } else {
                for id in ids {
                    if !store.set_read(*id, true)? {
                        eprintln!("no message with id {id}");
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Unread { id } => {
            if !open_store(&cli)?.set_read(*id, false)? {
                bail!("no message with id {id}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Ack { id } => {
            let engine = build_engine(&cli, load_session().await?, mpsc::unbounded_channel().0)?;
            engine.acknowledge(*id).await?;
            println!("Acknowledged. Pushover will stop repeating it on all your devices.");
            Ok(ExitCode::SUCCESS)
        }
    }
}

// ---------------------------------------------------------------- sign in

async fn login(cli: &Cli, device_name: Option<String>, yes: bool) -> Result<ExitCode> {
    let keyring = KeyringStore::connect()
        .await
        .context("cannot reach the desktop keyring (Secret Service)")?;
    if let Some(existing) = keyring.load().await? {
        bail!(
            "already signed in as device {:?}. Run `pushcenter logout` first to sign in again.",
            existing.device_name
        );
    }

    let device_name = device_name.unwrap_or_else(gui::setup::default_device_name);
    if !is_valid_device_name(&device_name) {
        bail!("device name {device_name:?} must be 1-25 characters of A-Z, a-z, 0-9, _ or -");
    }

    println!("{BANNER}\n");
    println!(
        "This signs in to your Pushover account and registers this computer as a new\n\
         Open Client device named {device_name:?}. Pushover licenses Open Client devices\n\
         as desktop devices: registering starts a 30-day trial, after which a\n\
         Pushover for Desktop licence is required (https://pushover.net/clients/desktop).\n\
         Your password is used once and not stored."
    );
    if !yes && !confirm("Continue?")? {
        println!("Cancelled.");
        return Ok(ExitCode::SUCCESS);
    }

    let email = prompt("Pushover email: ")?;
    let password = rpassword::prompt_password("Password: ")?;
    let api = api(cli)?;

    let secret = match api.login(&email, &password, None).await? {
        LoginOutcome::LoggedIn { secret } => secret,
        LoginOutcome::TwoFactorRequired => {
            let code = prompt("Two-factor code: ")?;
            match api.login(&email, &password, Some(code.trim())).await? {
                LoginOutcome::LoggedIn { secret } => secret,
                LoginOutcome::TwoFactorRequired => bail!("two-factor code was not accepted"),
            }
        }
    };
    drop(password);

    let device_id = api
        .register_device(&secret, &device_name)
        .await
        .context("signed in, but registering the device failed (try --device-name)")?;
    keyring
        .save(&Session {
            secret,
            device_id,
            device_name: device_name.clone(),
        })
        .await
        .context("registered, but could not save the session to the keyring")?;

    println!(
        "\nSigned in. Device {device_name:?} is registered and the session is in your keyring.\n\
         Next: `pushcenter listen`."
    );
    Ok(ExitCode::SUCCESS)
}

async fn logout() -> Result<ExitCode> {
    let keyring = KeyringStore::connect().await?;
    let had = keyring.load().await?;
    keyring.clear().await?;
    match had {
        Some(s) => println!(
            "Session removed from this computer. Device {:?} still exists on your Pushover\n\
             account; delete it on pushover.net if you no longer want it. Local history is kept\n\
             ({}).",
            s.device_name,
            Store::default_path()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        ),
        None => println!("Not signed in."),
    }
    Ok(ExitCode::SUCCESS)
}

async fn status(cli: &Cli) -> Result<ExitCode> {
    match KeyringStore::connect().await {
        Ok(k) => match k.load().await? {
            Some(s) => println!("Signed in as device {:?}.", s.device_name),
            None => println!("Not signed in. Run `pushcenter login`."),
        },
        Err(e) => println!("Keyring unavailable: {e}"),
    }
    let path = db_path(cli)?;
    let store = Store::open(&path)?;
    println!("History: {}", path.display());
    println!("Unread: {}", store.unread_count()?);
    let pending = store.pending_acks()?;
    if !pending.is_empty() {
        println!(
            "Emergency messages awaiting acknowledgement: {}",
            pending.len()
        );
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------- receiving

async fn listen(cli: &Cli) -> Result<ExitCode> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = build_engine(cli, load_session().await?, tx)?;

    let printer = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            match event {
                EngineEvent::CaughtUp(msgs) => {
                    println!("{} message(s) were waiting; stored as unread.", msgs.len());
                }
                EngineEvent::NewMessages(msgs) => {
                    for m in msgs {
                        println!("{}", arrival_line(&m));
                    }
                }
                EngineEvent::Connected => tracing::info!("connected"),
                EngineEvent::Disconnected { reason, retry_in } => {
                    tracing::warn!("{reason}; retrying in {}s", retry_in.as_secs().max(1));
                }
            }
            let _ = std::io::stdout().flush();
        }
    });

    let stop = tokio::select! {
        stop = engine.run() => Some(stop),
        _ = shutdown_signal() => None,
    };
    drop(engine);
    let _ = printer.await;

    match stop {
        None => Ok(ExitCode::SUCCESS),
        Some(reason) => {
            eprintln!("pushcenter: stopped: {}", explain(&reason));
            // 2 = needs the user; systemd should not restart-loop on it.
            Ok(ExitCode::from(2))
        }
    }
}

async fn sync_once(cli: &Cli) -> Result<ExitCode> {
    let engine = build_engine(cli, load_session().await?, mpsc::unbounded_channel().0)?;
    let fresh = engine.sync().await?;
    for m in &fresh {
        println!("{}", arrival_line(m));
    }
    println!("{} new message(s).", fresh.len());
    Ok(ExitCode::SUCCESS)
}

fn explain(reason: &StopReason) -> String {
    match reason {
        StopReason::SessionInvalid => {
            "Pushover no longer accepts this session. Run `pushcenter logout` then `pushcenter login`.".into()
        }
        StopReason::PermanentError => "Pushover reported a permanent error for this device (often an expired \
             licence or a disabled device). Check pushover.net, then sign in again."
            .into(),
        StopReason::LoggedInElsewhere => {
            "this device was signed in from another session, which closed this one.".into()
        }
        StopReason::Fatal(e) => e.clone(),
    }
}

async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler");
        tokio::select! {
            _ = ctrl_c => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    let _ = ctrl_c.await;
}

// ---------------------------------------------------------------- plumbing

fn api(cli: &Cli) -> Result<ApiClient> {
    Ok(match &cli.api_base {
        Some(base) => ApiClient::with_base(base.clone())?,
        None => ApiClient::new()?,
    })
}

fn db_path(cli: &Cli) -> Result<PathBuf> {
    cli.db
        .clone()
        .or_else(Store::default_path)
        .ok_or_else(|| anyhow!("cannot find a data directory; pass --db"))
}

fn open_store(cli: &Cli) -> Result<Store> {
    let path = db_path(cli)?;
    Store::open(&path).with_context(|| format!("opening {}", path.display()))
}

async fn load_session() -> Result<Session> {
    let keyring = KeyringStore::connect()
        .await
        .context("cannot reach the desktop keyring (Secret Service)")?;
    keyring
        .load()
        .await?
        .ok_or_else(|| anyhow!("not signed in. Run `pushcenter login` first."))
}

fn build_engine(
    cli: &Cli,
    session: Session,
    events: mpsc::UnboundedSender<EngineEvent>,
) -> Result<Engine> {
    let store: SharedStore = Arc::new(Mutex::new(open_store(cli)?));
    let mut config = EngineConfig::default();
    if let Some(url) = &cli.push_url {
        config.push_url = url.clone();
    }
    Ok(Engine::new(api(cli)?, store, session, config, events))
}

fn prompt(label: &str) -> Result<String> {
    print!("{label}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let line = line.trim().to_string();
    if line.is_empty() {
        bail!("no input");
    }
    Ok(line)
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes" | "YES" | "Yes"))
}

// ---------------------------------------------------------------- output

fn local_time(unix: i64, fmt: &str) -> String {
    jiff::Timestamp::from_second(unix)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime(fmt)
                .to_string()
        })
        .unwrap_or_else(|_| unix.to_string())
}

fn priority_mark(p: i8) -> &'static str {
    match p {
        i8::MIN..=-2 => "  ",
        -1 => " ·",
        0 => "  ",
        1 => " !",
        _ => "!!",
    }
}

fn list_line(m: &StoredMessage) -> String {
    let msg = &m.message;
    format!(
        "{} {}{} {:>19}  {}  [{}] {}",
        if m.read { " " } else { "●" },
        priority_mark(msg.priority),
        if msg.needs_ack() { "ACK" } else { "   " },
        msg.id,
        local_time(msg.date, "%Y-%m-%d %H:%M"),
        msg.app,
        one_line(msg, 80),
    )
}

fn arrival_line(m: &Message) -> String {
    format!(
        "[{}]{} {} — {}{}",
        local_time(m.date, "%H:%M"),
        priority_mark(m.priority),
        m.app,
        one_line(m, 120),
        if m.needs_ack() {
            format!("  (emergency: `pushcenter ack {}`)", m.id)
        } else {
            String::new()
        }
    )
}

fn one_line(m: &Message, max: usize) -> String {
    let body = plain_text(m)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let text = match &m.title {
        Some(t) => format!("{t}: {body}"),
        None => body,
    };
    if text.chars().count() > max {
        let cut: String = text.chars().take(max - 1).collect();
        format!("{cut}…")
    } else {
        text
    }
}

fn print_full(m: &StoredMessage) {
    let msg = &m.message;
    println!("{}", msg.display_title());
    println!(
        "{} · {} · priority {}{}",
        msg.app,
        local_time(msg.date, "%Y-%m-%d %H:%M:%S %Z"),
        msg.priority,
        if msg.needs_ack() {
            " · NOT ACKNOWLEDGED"
        } else {
            ""
        }
    );
    println!("\n{}\n", plain_text(msg));
    if let Some(url) = &msg.url {
        match &msg.url_title {
            Some(t) => println!("{t}: {url}"),
            None => println!("{url}"),
        }
    }
    println!("id {}", msg.id);
}

/// Pushover's HTML subset (b, i, u, font, a) reduced to plain text.
fn plain_text(m: &Message) -> String {
    if !m.html {
        return m.message.clone();
    }
    let mut out = String::with_capacity(m.message.len());
    let mut in_tag = false;
    for c in m.message.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(title: Option<&str>, body: &str, html: bool) -> Message {
        Message {
            id: 1,
            umid: 1,
            title: title.map(Into::into),
            message: body.into(),
            app: "app".into(),
            aid: 1,
            icon: None,
            date: 0,
            priority: 0,
            sound: None,
            url: None,
            url_title: None,
            acked: false,
            receipt: None,
            html,
        }
    }

    #[test]
    fn banner_states_unofficial_status() {
        // Pushover's distribution guidelines require clients to say they
        // are unofficial; keep that in every user-facing banner.
        assert!(BANNER.contains("unofficial Pushover Open Client"));
    }

    #[test]
    fn default_device_name_is_valid() {
        assert!(is_valid_device_name(&gui::setup::default_device_name()));
    }

    #[test]
    fn html_is_flattened() {
        let msg = m(None, "<b>Disk</b> at 82% &amp; rising", true);
        assert_eq!(plain_text(&msg), "Disk at 82% & rising");
        let plain = m(None, "<b>literal</b>", false);
        assert_eq!(plain_text(&plain), "<b>literal</b>");
    }

    #[test]
    fn one_line_joins_and_truncates() {
        let msg = m(Some("Title"), "line one\nline   two", false);
        assert_eq!(one_line(&msg, 80), "Title: line one line two");
        assert_eq!(one_line(&msg, 10).chars().count(), 10);
    }
}
