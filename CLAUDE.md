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

- A Cargo workspace: `crates/pushcenter-core` (library: API client,
  WebSocket listener, SQLite history, keyring, icon cache, reconnecting
  engine) and `crates/pushcenter` (binary: GTK 4 + libadwaita desktop app
  with panel icon and GNotifications when run without arguments, plus a CLI).
- `crates/pushcenter/data/`: launcher entry, app icon SVG, stylesheet
  (embedded; the app writes the entry and icon into `~/.local/share` itself).
- An optional systemd **user** unit under `packaging/` for headless `listen`.
- Packages built by GitHub Actions (`.github/workflows/packages.yml`): `.deb`
  (Ubuntu 24.04 runner), `.rpm` (Fedora 42 container), and experimental
  Windows installer (MSYS2 UCRT64 + Inno Setup) and macOS `.dmg` (Homebrew +
  dylibbundler, ad-hoc signed). Tags `v*` create a **draft** release; never
  publish a release or push a tag without Brad's go-ahead.
- Website `site/` → GitHub Pages https://stancel.github.io/PushCenter/ via
  `.github/workflows/pages.yml`; `packaging/scripts/build-site.sh _site`
  assembles it (copies the icon and screenshots in). Preview locally with
  `python3 -m http.server --directory _site`. Font is self-hosted
  (Atkinson Hyperlegible Next, OFL in `site/fonts/`): no third-party requests.
- Search engines: `site/sitemap.xml` (build script fills `<lastmod>`);
  `site/robots.txt` is ignored while the site lives under `/PushCenter/`
  (crawlers read only host-root robots.txt). `site/<32-hex>.txt` is the
  public IndexNow key; resubmit after big changes with
  `curl -X POST https://api.indexnow.org/indexnow -H 'Content-Type: application/json' -d '{"host":"stancel.github.io","key":"<key>","keyLocation":"https://stancel.github.io/PushCenter/<key>.txt","urlList":["https://stancel.github.io/PushCenter/"]}'`.
  Google needs Brad's Search Console (URL-prefix property
  `https://stancel.github.io/PushCenter/`, HTML-tag verification in
  `site/index.html`, then submit `sitemap.xml`).
- Release checklist beyond the tag: bump `packaging/aur/PKGBUILD`
  (`pkgver`, `sha256sums`, `.SRCINFO`) and the fallback v-links in
  `site/index.html` (the page otherwise reads the latest release from the
  GitHub API).
- Flatpak: `packaging/flatpak/` (GNOME 51, offline cargo build). After any
  `Cargo.lock` change run `packaging/flatpak/cargo-sources.py` (our own
  stdlib script; the upstream flatpak-cargo-generator is NOT used) and commit
  `cargo-sources.json` — CI checks it. No Flathub submission (see the
  hard constraint above). Local Flatpak builds are
  impractical here (Flathub downloads ~250 KB/s); rely on the CI `flatpak`
  job. Under Flatpak the app uses the Background portal for Start at Login
  and registers the tray without a bus name (`config::in_flatpak()`).
- AUR registration watcher (laptop, outside this repo):
  `~/.local/share/aur-registration-watch/watch.sh` run by the user timer
  `aur-registration-watch.timer`; log `watch.log` beside it. Reads Arch news +
  aur-general feeds only (the register page serves scripts an anti-bot page),
  one notification per new matching title, self-disables after 90 days.
  Remove it once the AUR package is published:
  `systemctl --user disable --now aur-registration-watch.timer` and delete the
  two unit files and the folder.
- AUR: `packaging/aur/PKGBUILD` (+ `.SRCINFO` from `makepkg --printsrcinfo`).
  Test in `archlinux:latest` as a non-root user; set a fast mirrorlist first
  (default geo mirror can crawl at ~150 KB/s from here). Keep
  `options=('!lto' '!debug')`: makepkg C LTO breaks the aws-lc link.
- Icon sources in `images/` (Brad's artwork). `PushCenter-logo.svg` is the
  README logo for GitHub's light theme, `PushCenter-logo2.svg` (white "Push")
  for the dark theme, via `#gh-light-mode-only` / `#gh-dark-mode-only`. The app icon is
  `crates/pushcenter/data/io.github.stancel.PushCenter.svg`, a copy of
  `images/PushCenter-icon.svg`; PNGs are rendered at build time.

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
- **Tests never use real credentials.** Unit/integration tests run against
  wiremock and a local WebSocket server. `tests/live.rs` (ignored by default)
  hits real Pushover with an obviously fake session only. Never call
  `pushcenter login` or `KeyringStore::save/clear` on Brad's behalf.
- **Never start the real desktop app or `listen` for Brad.** Both connect
  with his session; Pushover allows one live connection per device and
  closes the older one (his running copy would stop). Test the UI with
  `--demo` under Broadway (below), which uses no account, keyring, tray or
  notifications.
- **Build output lives outside `~`** (`~` is Syncthing-replicated): the
  git-ignored `.cargo/config.toml` sets `target-dir =
  "/var/tmp/cargo-target/pushcenter"`. Recreate it on a new checkout before
  building. Binaries: `/var/tmp/cargo-target/pushcenter/debug/pushcenter`.
- **Never generate Flathub manifests or open, automate or reply to Flathub
  submission PRs.** Flathub's Generative AI policy forbids it (manifests must
  have no AI-generated or AI-assisted content, even disclosed) and their PR
  template tells agents to refuse. Research and explanation only; Brad does
  Flathub work by hand and must disclose AI-generated code. The in-repo
  `packaging/flatpak/` manifest is for our own release bundle only.
- Using an Open Client device requires a Pushover for Desktop licence (one-time
  purchase, 30-day trial after device activation).

API reference: <https://pushover.net/api/client>

## Machine Details

| Detail | Value |
|--------|-------|
| Hostname | brad-pf-laptop (development and daily use; the parent CLAUDE.md's "Cybertron" does not apply here) |
| OS | Ubuntu 24.04 LTS, GNOME Shell 46 on X11, `ubuntu-appindicators` extension enabled |
| GTK | GTK 4.14.5, libadwaita 1.5.0 (dev packages installed); crate features capped at `v4_14` / `v1_5` |
| Repository Path | `~/DevOps-Personal/Internal-Tools/PushCenter/` |
| Git | Own repo (not the parent Internal-Tools repo), branch `master`, remote `git@github.com:stancel/PushCenter.git` |
| Toolchain | rustup / cargo in `~/.cargo/bin`, rust-analyzer LSP plugin enabled |

## Key Scripts

| Script | Purpose | Repo Path | Deployed Path |
|--------|---------|-----------|---------------|
| `pushcenter` | No args: desktop app (`--hidden` for autostart, `--demo` for sample data). Subcommands: `login`, `logout`, `status`, `listen`, `sync`, `list`, `apps`, `show`, `read`, `unread`, `ack` | `crates/pushcenter/src/main.rs`, GUI in `crates/pushcenter/src/gui/` | `/usr/bin/pushcenter` on brad-pf-laptop (v0.1.0 `.deb`, running with Start at Login; v0.1.1 is released but not yet installed there). `cargo install` puts it in `~/.cargo/bin/` |
| `pushcenter-core` | Library: `api`, `push`, `store`, `secrets`, `icons`, `engine`, `backoff`, `model`, `error` | `crates/pushcenter-core/src/` | (linked into the binary) |
| `io.github.stancel.PushCenter.desktop` + `.svg` | Launcher entry and icon | `crates/pushcenter/data/` | Packages: `/usr/share/applications/`, `/usr/share/icons/hicolor/`. `cargo install` only: the app writes them to `~/.local/share/...` (skipped when a system entry exists) |
| autostart entry | "Start at Login" menu toggle | generated in `gui/config.rs` | `~/.config/autostart/io.github.stancel.PushCenter.desktop` |

## Systemd Units

| Unit File | Deployed Path | Status Command |
|-----------|---------------|----------------|
| `pushcenter.service` (optional; headless `pushcenter listen` only, never alongside the desktop app; exit 2 = needs sign-in, not restarted) | `~/.config/systemd/user/pushcenter.service` | `systemctl --user status pushcenter.service` |

## Key Commands

```bash
cd ~/DevOps-Personal/Internal-Tools/PushCenter

# Build, test, lint
cargo build
cargo test                       # offline: wiremock + local WebSocket server
cargo test -p pushcenter-core --test live -- --ignored   # real Pushover, fake session
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# Run (Brad does `login` himself: it needs his password and starts the
# Pushover for Desktop trial on a new device — never run it for him)
cargo run -q -- status
cargo run -q -- list --unread
cargo run -q -- --demo                  # desktop app, sample data, no account

# Off-screen UI check: demo under GTK Broadway, screenshot with Playwright
# (python3 + playwright installed; uses the installed google-chrome).
gtk4-broadwayd :7 &
GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 \
  /var/tmp/cargo-target/pushcenter/debug/pushcenter --demo &
# then open http://127.0.0.1:8087/ in headless Chrome and screenshot.
# Kill by exact command line, never `pkill pushcenter` (Brad's copy):
kill $(pgrep -f '^/var/tmp/cargo-target/pushcenter/debug/pushcenter --demo')
# Broadway quirk: after one mouse click the pointer grab sticks, so later
# clicks land in the first-clicked widget. Use one click per fresh instance,
# or keys (j/k/m//). Not a PushCenter bug; GNOME Calculator does the same.

# Packages locally, same scripts as CI (clean containers, nothing installed
# on the host; chown the outputs back afterwards)
docker run --rm -v "$PWD":/src -w /src -e CARGO_TARGET_DIR=/build/target ubuntu:24.04 \
  bash -c '...apt deps + rustup + cargo install cargo-deb...; packaging/scripts/build-deb.sh'
# (fedora:42 + cargo-generate-rpm + packaging/scripts/build-rpm.sh for .rpm)

# CI status / manual package build
gh run list --limit 5
gh workflow run packages.yml          # builds all packages, no release
gh run watch

# Lint docs
rstcheck --report-level warning *.rst docs/*.rst

# Deploy (the app installs its launcher entry and icon on first start)
cargo install --path crates/pushcenter
```

## Troubleshooting

```bash
git status
git log --oneline -10
rstcheck --report-level warning *.rst docs/*.rst
ls -la

# Point the CLI at a scratch database instead of the real history
pushcenter --db /tmp/pc-test.db status

# Verbose logs (engine and UI selection handlers)
RUST_LOG=pushcenter_core=debug,pushcenter=debug pushcenter

# Notifications not appearing? GNOME needs the launcher entry with the app id
ls /usr/share/applications/io.github.stancel.PushCenter.desktop \
   ~/.local/share/applications/io.github.stancel.PushCenter.desktop
dpkg -l pushcenter                    # installed package version
# and GNOME Settings > Notifications > PushCenter must be enabled

# Is the desktop app already running (single instance on the session bus)?
gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
  --method org.freedesktop.DBus.NameHasOwner io.github.stancel.PushCenter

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
