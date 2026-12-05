# PushCenter

**PushCenter – Desktop Push Notifications.** An unofficial Pushover Open
Client for the Linux desktop, written in Rust. Public, GPL-3.0-or-later, at
<https://github.com/stancel/PushCenter>.

## Project Purpose

Brad gets Pushover notifications all day (including from his own
`agent-notify-hook.sh` channel). When he is at the computer, finding and
unlocking his phone to read them is friction. PushCenter registers the desktop
as its own Pushover device, receives every message in real time, shows it as
a native GNOME notification, keeps a searchable history, and lets him mark
messages read (and acknowledge emergency-priority ones) from the keyboard.

Artifacts produced:

- A Rust binary, `pushcenter` (GTK4 + libadwaita window, tray icon, background
  listener).
- A systemd **user** unit and an XDG `.desktop` file under `packaging/`.

### Hard constraints — read before changing names, branding or storage

- **The word "Pushover" must never be in the product name** (repo, binary,
  window title, app id). Pushover's Open Client distribution guidelines forbid
  it, and require the app to say plainly that it is an *unofficial Pushover
  Open Client, not released or supported by Pushover*. Keep that sentence in
  the README, `--help`, the About dialog and any store listing. Do not use the
  Pushover logo as the app icon. Public tagline: "PushCenter – Desktop Push
  Notifications".
- **This repo is public.** No secrets in any commit: no Pushover email,
  password, session secret, device id, user key or app token, and no real
  message content in fixtures or screenshots. The session secret and device
  id live in the Secret Service keyring (GNOME Keyring) only.
- **"Mark read" does not clear the phone.** The public Open Client API only
  deletes messages *for this device*. Pushover mentions cross-device dismissal
  sync via `umid`, but documents no endpoint for it. Only emergency-priority
  acknowledgements sync across devices. Do not promise phone-side dismissal
  unless that is verified (TODO item).
- Using an Open Client device requires a Pushover for Desktop licence (one-time
  purchase, 30-day trial after device activation).

API reference: <https://pushover.net/api/client>

## Machine Details

| Detail | Value |
|--------|-------|
| Hostname | Cybertron |
| OS | Ubuntu 24.04 LTS |
| Local IP | 10.0.1.220 |
| Repository Path | `~/DevOps-Personal/Internal-Tools/PushCenter/` |
| Git | Own repo (not the parent Internal-Tools repo), branch `master`, remote `git@github.com:stancel/PushCenter.git` |
| Toolchain | rustup / cargo in `~/.cargo/bin`, rust-analyzer LSP plugin enabled |

## Key Scripts

| Script | Purpose | Repo Path | Deployed Path |
|--------|---------|-----------|---------------|
| `pushcenter` | The client binary: window, tray, notifications, background listener | `src/main.rs` (scaffold only so far) | `~/.cargo/bin/pushcenter` (via `cargo install --path .`) |
| `io.github.stancel.PushCenter.desktop` | App launcher entry | `packaging/desktop/` | `~/.local/share/applications/` |

## Systemd Units

| Unit File | Deployed Path | Status Command |
|-----------|---------------|----------------|
| `pushcenter.service` (user unit, draft) | `~/.config/systemd/user/pushcenter.service` | `systemctl --user status pushcenter.service` |

## Key Commands

```bash
cd ~/DevOps-Personal/Internal-Tools/PushCenter

# Build, test, lint
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# Run
cargo run -- --help

# Lint docs
rstcheck --report-level warning *.rst docs/*.rst

# Deploy (once the client exists)
cargo install --path .
cp packaging/desktop/io.github.stancel.PushCenter.desktop ~/.local/share/applications/
cp packaging/systemd/pushcenter.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now pushcenter.service
```

## Troubleshooting

```bash
git status
git log --oneline -10
rstcheck --report-level warning *.rst docs/*.rst
ls -la

# Service and logs
systemctl --user status pushcenter.service
journalctl --user -u pushcenter.service -f

# Is a notification server / tray host present?
gdbus call --session --dest org.freedesktop.Notifications \
  --object-path /org/freedesktop/Notifications \
  --method org.freedesktop.Notifications.GetServerInformation
gnome-extensions list --enabled | grep -i appindicator

# Stored credentials (never paste the output anywhere)
secret-tool search --all application pushcenter

# Pre-push secret check — must print nothing
git grep -nIiE 'secret=|password=|device_id=|token=' -- ':!*.rst' ':!CLAUDE.md'
```

## Related Projects and Documentation

| Resource | Location | Relevance |
|----------|----------|-----------|
| Pushover Open Client API | <https://pushover.net/api/client> | The protocol PushCenter implements; also the distribution rules |
| `agent-notify-hook.sh` / `notify-brad` skill | `~/.local/bin/`, webhook server on cloud-cybertron | Sends Brad's agent notifications to Pushover; PushCenter is where they will show up on the desktop |
| GitHub repo | <https://github.com/stancel/PushCenter> | Public home, issues, contributions |
| Writings docs | none yet | Candidate for `~/Writings/Linux/` once usable |

Shared conventions (git workflow, documentation standards, file structure) are inherited from the parent `~/DevOps-Personal/Internal-Tools/CLAUDE.md` — NOT duplicated here.

**Important:** Do NOT include 'Co-Authored-By' or 'Authored-by' lines in commit messages.
