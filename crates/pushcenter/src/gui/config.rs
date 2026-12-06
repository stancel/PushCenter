// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! User settings in `$XDG_CONFIG_HOME/pushcenter/settings.json`, plus the
//! XDG autostart entry for "Start at Login".

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// No popups except emergency messages.
    pub do_not_disturb: bool,
    /// Closing the window keeps PushCenter running in the background.
    pub run_in_background: bool,
    /// Start at Login, as last requested. Only consulted under Flatpak,
    /// where the Background portal cannot be asked for the current state.
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            run_in_background: true,
            autostart: false,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("pushcenter").join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        settings_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = settings_path() else { return };
        let result = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
            std::fs::write(&path, json)
        })();
        if let Err(e) = result {
            tracing::warn!("could not save settings: {e}");
        }
    }
}

fn autostart_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| {
        d.join("autostart")
            .join(format!("{}.desktop", super::APP_ID))
    })
}

/// Running inside a Flatpak sandbox.
pub fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

pub fn autostart_enabled(settings: &Settings) -> bool {
    if in_flatpak() {
        settings.autostart
    } else {
        autostart_path().is_some_and(|p| p.is_file())
    }
}

/// Under Flatpak, ask the Background portal to (not) start PushCenter at
/// login. The desktop may show a one-time permission prompt; the answer
/// arrives asynchronously and is only logged.
fn request_background(autostart: bool) {
    use gtk::gio;
    use gtk::glib::{self, prelude::ToVariant};
    let bus = match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(bus) => bus,
        Err(e) => {
            tracing::warn!("no session bus for the Background portal: {e}");
            return;
        }
    };
    let options = glib::VariantDict::new(None);
    options.insert("reason", "Receive notifications while the window is closed");
    options.insert("autostart", autostart);
    options.insert(
        "commandline",
        vec!["pushcenter".to_string(), "--hidden".to_string()],
    );
    options.insert("dbus-activatable", false);
    let params = glib::Variant::tuple_from_iter(["".to_variant(), options.end()]);
    bus.call(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
        "RequestBackground",
        Some(&params),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        |result| {
            if let Err(e) = result {
                tracing::warn!("Background portal request failed: {e}");
            }
        },
    );
}

/// Create or remove `~/.config/autostart/<app id>.desktop`, which starts
/// PushCenter hidden (tray and notifications only) when you log in. Under
/// Flatpak, ask the Background portal instead.
pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
    if in_flatpak() {
        request_background(enabled);
        return Ok(());
    }
    let Some(path) = autostart_path() else {
        return Ok(());
    };
    if !enabled {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(
        &path,
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=PushCenter\n\
             Comment=Desktop push notifications (unofficial Pushover Open Client)\n\
             Exec={} --hidden\n\
             Icon={}\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            super::install::exec_command(),
            super::APP_ID
        ),
    )
}
