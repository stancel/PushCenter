// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Made-up messages for `pushcenter --demo`: lets you look at the UI (and
//! take screenshots for the README) without an account or real data.

use pushcenter_core::{Message, Store};

fn m(
    id: u64,
    minutes_ago: i64,
    app: &str,
    aid: u64,
    title: Option<&str>,
    body: &str,
    priority: i8,
) -> Message {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Message {
        id,
        umid: id,
        title: title.map(Into::into),
        message: body.into(),
        app: app.into(),
        aid,
        icon: None,
        date: now - minutes_ago * 60,
        priority,
        sound: None,
        url: None,
        url_title: None,
        acked: false,
        receipt: None,
        html: false,
    }
}

pub fn fill(store: &mut Store) -> pushcenter_core::Result<()> {
    let mut msgs = vec![
        m(
            1,
            4,
            "Backups",
            101,
            Some("Nightly backup finished"),
            "All 6 Docker Compose apps backed up in 4m 12s.\nLargest: postgres (2.1 GB). Next run 02:00.",
            0,
        ),
        m(
            2,
            11,
            "Grafana",
            102,
            Some("Disk usage above 80%"),
            "/var on build-server is at 82% and rising about 1% per day.",
            1,
        ),
        m(
            3,
            38,
            "GitHub Actions",
            103,
            Some("CI passed on master"),
            "PushCenter · fmt, clippy and 40 tests passed in 2m 31s.",
            -1,
        ),
        m(
            4,
            95,
            "Home Assistant",
            104,
            None,
            "Front door unlocked by keypad.",
            0,
        ),
        m(
            5,
            60 * 5,
            "Backups",
            101,
            Some("Offsite sync complete"),
            "Replicated 18.4 GB to the offsite pool.",
            -1,
        ),
        m(
            6,
            60 * 26,
            "Grafana",
            102,
            Some("Certificate expires in 14 days"),
            "example.org renews automatically; no action needed unless this repeats.",
            0,
        ),
        m(
            7,
            60 * 30,
            "Agent Notify",
            105,
            Some("Long run finished"),
            "Upgrade to 2.1.3 done, all 6 containers healthy.",
            0,
        ),
        m(
            8,
            60 * 50,
            "Home Assistant",
            104,
            Some("Washer done"),
            "The washing machine finished its cycle.",
            -2,
        ),
    ];
    let mut html = m(
        9,
        60 * 52,
        "Agent Notify",
        105,
        Some("Review needed"),
        "PR <b>#42</b> is ready: <i>fix reconnect backoff</i>. Details at https://example.com/pr/42",
        0,
    );
    html.html = true;
    html.url = Some("https://example.com/pr/42".into());
    html.url_title = Some("Open pull request".into());
    msgs.push(html);
    let mut emergency = m(
        10,
        2,
        "Pager",
        106,
        Some("Website down"),
        "https://example.org has failed 3 health checks in a row (HTTP 502).",
        2,
    );
    emergency.receipt = Some("demoReceipt".into());
    msgs.push(emergency);

    store.insert_new(&msgs)?;
    for id in [5, 6, 7, 8] {
        store.set_read(id, true)?;
    }
    Ok(())
}
