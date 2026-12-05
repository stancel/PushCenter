// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Panel icon (StatusNotifierItem) via `ksni`.
//!
//! On Ubuntu's GNOME the `ubuntu-appindicators` extension hosts it; the
//! unread count is shown as the Ayatana label beside the icon, and the icon
//! itself is drawn here (a bell, dimmed when offline or in Do Not Disturb,
//! with a red dot when something is unread). Menu actions are sent to the
//! GTK main loop as [`TrayCmd`]s.

#[cfg(target_os = "linux")]
use gtk::cairo;
#[cfg(target_os = "linux")]
use ksni::menu::{CheckmarkItem, StandardItem};
#[cfg(target_os = "linux")]
use ksni::{Icon, MenuItem, ToolTip};
#[cfg(target_os = "linux")]
use std::f64::consts::PI;

/// Handle to the running panel icon. Only Linux has one so far; macOS
/// (menu bar) and Windows (notification area) are on the TODO list.
#[cfg(target_os = "linux")]
pub type Handle = ksni::Handle<PcTray>;
#[cfg(not(target_os = "linux"))]
pub type Handle = ();

#[derive(Debug, Clone)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum TrayCmd {
    ToggleWindow,
    ShowWindow,
    ShowMessage(u64),
    MarkAllRead,
    SetDnd(bool),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conn {
    Connecting,
    Connected,
    Offline,
    SignedOut,
}

impl Conn {
    pub fn describe(self) -> &'static str {
        match self {
            Conn::Connecting => "Connecting…",
            Conn::Connected => "Connected",
            Conn::Offline => "Offline, reconnecting…",
            Conn::SignedOut => "Not signed in",
        }
    }
}

#[cfg(target_os = "linux")]
pub struct PcTray {
    pub unread: u64,
    pub dnd: bool,
    pub conn: Conn,
    /// Newest unread messages: (id, one-line label).
    pub recent: Vec<(u64, String)>,
    tx: async_channel::Sender<TrayCmd>,
}

#[cfg(target_os = "linux")]
impl PcTray {
    pub fn new(tx: async_channel::Sender<TrayCmd>, dnd: bool) -> Self {
        Self {
            unread: 0,
            dnd,
            conn: Conn::Connecting,
            recent: Vec::new(),
            tx,
        }
    }

    fn send(&self, cmd: TrayCmd) {
        let _ = self.tx.try_send(cmd);
    }
}

#[cfg(target_os = "linux")]
/// dbusmenu treats `_` as a mnemonic marker; show it literally.
fn menu_label(s: &str) -> String {
    s.replace('_', "__")
}

#[cfg(target_os = "linux")]
impl ksni::Tray for PcTray {
    fn id(&self) -> String {
        "pushcenter".into()
    }

    fn title(&self) -> String {
        "PushCenter".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let dim = self.dnd || matches!(self.conn, Conn::Offline | Conn::SignedOut);
        [22, 32, 48]
            .into_iter()
            .filter_map(|size| render_icon(size, self.unread > 0, dim))
            .collect()
    }

    fn x_ayatana_label(&self) -> String {
        if self.unread > 0 {
            self.unread.to_string()
        } else {
            String::new()
        }
    }

    fn x_ayatana_label_guide(&self) -> String {
        "999".into()
    }

    fn tool_tip(&self) -> ToolTip {
        let mut desc = match self.unread {
            0 => "No unread messages".to_string(),
            1 => "1 unread message".to_string(),
            n => format!("{n} unread messages"),
        };
        desc.push_str(" · ");
        desc.push_str(self.conn.describe());
        if self.dnd {
            desc.push_str(" · Do Not Disturb");
        }
        ToolTip {
            title: "PushCenter".into(),
            description: desc,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayCmd::ToggleWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        if self.recent.is_empty() {
            items.push(
                StandardItem {
                    label: "No unread messages".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        for (id, label) in &self.recent {
            let id = *id;
            items.push(
                StandardItem {
                    label: menu_label(label),
                    activate: Box::new(move |t: &mut Self| t.send(TrayCmd::ShowMessage(id))),
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Mark All Read".into(),
                enabled: self.unread > 0,
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::MarkAllRead)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            CheckmarkItem {
                label: "Do Not Disturb".into(),
                checked: self.dnd,
                activate: Box::new(|t: &mut Self| {
                    t.dnd = !t.dnd;
                    t.send(TrayCmd::SetDnd(t.dnd));
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Open PushCenter".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::ShowWindow)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit-symbolic".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::Quit)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

#[cfg(target_os = "linux")]
/// Draw the panel icon: a bell (light, for GNOME's dark top bar), dimmed
/// when `dim`, with a red dot when `badge`. Returns ARGB32 in network byte
/// order, not premultiplied, as StatusNotifierItem expects.
pub fn render_icon(size: i32, badge: bool, dim: bool) -> Option<Icon> {
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        let s = f64::from(size);
        cr.scale(s, s);
        let alpha = if dim { 0.55 } else { 1.0 };
        cr.set_source_rgba(0.965, 0.961, 0.957, alpha);

        // Knob, dome and flared body, clapper.
        cr.arc(0.5, 0.15, 0.06, 0.0, 2.0 * PI);
        cr.fill().ok()?;
        cr.move_to(0.25, 0.46);
        cr.arc(0.5, 0.46, 0.25, PI, 2.0 * PI);
        cr.line_to(0.77, 0.66);
        cr.line_to(0.88, 0.76);
        cr.line_to(0.12, 0.76);
        cr.line_to(0.23, 0.66);
        cr.close_path();
        cr.fill().ok()?;
        cr.arc(0.5, 0.85, 0.085, 0.0, 2.0 * PI);
        cr.fill().ok()?;

        if badge {
            // Cut a ring out of the bell so the dot reads clearly.
            cr.set_operator(cairo::Operator::Clear);
            cr.arc(0.78, 0.24, 0.24, 0.0, 2.0 * PI);
            cr.fill().ok()?;
            cr.set_operator(cairo::Operator::Over);
            cr.set_source_rgb(0.878, 0.106, 0.141);
            cr.arc(0.78, 0.24, 0.18, 0.0, 2.0 * PI);
            cr.fill().ok()?;
        }
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size as usize {
        for x in 0..size as usize {
            // Cairo ARGB32 is a native-endian u32, premultiplied.
            let i = y * stride + x * 4;
            let px = u32::from_ne_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            let a = (px >> 24) & 0xff;
            let unpremul = |c: u32| {
                (c * 255 + a / 2)
                    .checked_div(a)
                    .map_or(0, |v| v.min(255) as u8)
            };
            out.push(a as u8);
            out.push(unpremul((px >> 16) & 0xff));
            out.push(unpremul((px >> 8) & 0xff));
            out.push(unpremul(px & 0xff));
        }
    }
    Some(Icon {
        width: size,
        height: size,
        data: out,
    })
}

#[cfg(target_os = "linux")]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_expected_size_and_badge_pixels() {
        let plain = render_icon(32, false, false).unwrap();
        assert_eq!(plain.data.len(), 32 * 32 * 4);
        let badged = render_icon(32, true, false).unwrap();
        // Centre of the badge (0.78, 0.24) is opaque red.
        let (x, y) = ((0.78 * 32.0) as usize, (0.24 * 32.0) as usize);
        let i = (y * 32 + x) * 4;
        assert_eq!(badged.data[i], 255, "alpha");
        assert!(badged.data[i + 1] > 200 && badged.data[i + 2] < 60, "red");
        // Same spot without a badge is not red.
        assert!(plain.data[i + 1] < 200 || plain.data[i + 2] > 60);
    }

    #[test]
    fn menu_labels_escape_mnemonics() {
        assert_eq!(menu_label("disk_usage"), "disk__usage");
    }
}
