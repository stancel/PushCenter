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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            run_in_background: true,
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

pub fn autostart_enabled() -> bool {
    autostart_path().is_some_and(|p| p.is_file())
}

/// Create or remove `~/.config/autostart/<app id>.desktop`, which starts
/// PushCenter hidden (tray and notifications only) when you log in.
pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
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
