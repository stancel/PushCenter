// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Per-user desktop integration, written on startup when missing or out of
//! date:
//!
//! - `~/.local/share/applications/<app id>.desktop`: GNOME only shows a
//!   GApplication's notifications when a desktop file with its id exists,
//!   and it gives the launcher entry.
//! - `~/.local/share/icons/hicolor/scalable/apps/<app id>.svg`: app icon.
//!
//! Only these two files, named after PushCenter's own app id, are touched,
//! and nothing at all when a package already installed the entry system-wide.

use super::APP_ID;
use std::path::{Path, PathBuf};

pub const APP_ICON_SVG: &str = include_str!("../../data/io.github.stancel.PushCenter.svg");
const DESKTOP_TEMPLATE: &str = include_str!("../../data/io.github.stancel.PushCenter.desktop");

/// How a desktop file should start this binary: plain `pushcenter` when
/// that is what `PATH` finds, otherwise the absolute path.
pub fn exec_command() -> String {
    let Ok(me) = std::env::current_exe() else {
        return "pushcenter".into();
    };
    let on_path = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            let candidate = dir.join("pushcenter");
            candidate.is_file()
                && std::fs::canonicalize(&candidate).ok() == std::fs::canonicalize(&me).ok()
        })
    });
    if on_path {
        "pushcenter".into()
    } else {
        // Desktop-entry Exec quoting.
        format!(
            "\"{}\"",
            me.display()
                .to_string()
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
        )
    }
}

fn desktop_file_contents() -> String {
    DESKTOP_TEMPLATE.replace("Exec=pushcenter", &format!("Exec={}", exec_command()))
}

fn write_if_changed(path: &Path, contents: &str) -> std::io::Result<bool> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)?;
    Ok(true)
}

fn data_dir() -> Option<PathBuf> {
    dirs::data_dir()
}

/// Install or refresh the desktop file and icon. Returns true if anything
/// changed (GNOME may need a moment to notice a new desktop file).
/// True when a package (.deb, .rpm, Flatpak) already installed the
/// launcher entry somewhere on `XDG_DATA_DIRS`.
fn system_entry_exists() -> bool {
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.split(':').any(|d| {
        !d.is_empty()
            && Path::new(d)
                .join("applications")
                .join(format!("{APP_ID}.desktop"))
                .is_file()
    })
}

pub fn ensure_desktop_integration() -> bool {
    if system_entry_exists() {
        return false;
    }
    let Some(data) = data_dir() else { return false };
    let desktop = data.join("applications").join(format!("{APP_ID}.desktop"));
    let icon = data
        .join("icons/hicolor/scalable/apps")
        .join(format!("{APP_ID}.svg"));
    let mut changed = false;
    for (path, contents) in [
        (&desktop, desktop_file_contents()),
        (&icon, APP_ICON_SVG.to_string()),
    ] {
        match write_if_changed(path, &contents) {
            Ok(c) => changed |= c,
            Err(e) => tracing::warn!("could not write {}: {e}", path.display()),
        }
    }
    if changed {
        tracing::info!("installed desktop entry and icon for {APP_ID}");
    }
    changed
}

/// Make the app icon resolvable by GTK even before (or without) the
/// desktop integration above: write it under a private icon-theme root and
/// add that root to the display's icon theme.
pub fn register_icon_with_gtk() {
    let Some(root) = dirs::cache_dir().map(|d| d.join("pushcenter").join("theme")) else {
        return;
    };
    let path = root
        .join("hicolor/scalable/apps")
        .join(format!("{APP_ID}.svg"));
    if let Err(e) = write_if_changed(&path, APP_ICON_SVG) {
        tracing::warn!("could not write {}: {e}", path.display());
        return;
    }
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_search_path(&root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_file_has_required_keys() {
        let d = desktop_file_contents();
        assert!(d.starts_with("[Desktop Entry]"));
        assert!(d.contains(&format!("Icon={APP_ID}")));
        assert!(d.contains("X-GNOME-UsesNotifications=true"));
        assert!(d.contains("unofficial Pushover Open Client"));
        assert!(d.lines().any(|l| l.starts_with("Exec=")));
    }

    #[test]
    fn icon_is_svg() {
        assert!(APP_ICON_SVG.contains("<svg"));
    }
}
