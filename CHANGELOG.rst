.. _pushcenter-changelog:

######################################################################
Changelog
######################################################################

.. _pushcenter-changelog-2026-12-06:

2026-12-06
======================================================================

.. _pushcenter-changelog-2026-12-06-laptop-0-1-1:

Laptop upgraded to 0.1.1
----------------------------------------------------------------------

- brad-pf-laptop now runs the v0.1.1 ``.deb`` (was 0.1.0); the
  download was checked against the release's ``SHA256SUMS``

.. _pushcenter-changelog-2026-12-06-docs-sync:

Documentation sync
----------------------------------------------------------------------

- ``TODO.rst``: marked done what is done (login and listen on Brad's
  account, the ``.deb`` installed with *Start at Login*, the icon
  cache, connection state in the panel icon and window banner, the
  website fallback links); noted the Pushover support question as
  sent; added upgrading the laptop to 0.1.1; removed duplicate items
- ``CLAUDE.md`` and ``docs/architecture.rst``: the binary, launcher
  entry and icons live under ``/usr`` when installed from a package,
  not ``~/.cargo/bin`` and ``~/.local/share``; release checklist for
  the AUR ``PKGBUILD`` and website fallback links; README logo notes
- ``README.rst``: file tree lists ``build-site``, the AUR ``LICENSE``,
  both logos and the sitemap; CI line mentions the
  ``cargo-sources.json`` check; release steps include the AUR and
  website bumps

.. _pushcenter-changelog-2026-12-06-readme-logo:

README logo
----------------------------------------------------------------------

- ``README.rst`` shows the PushCenter wordmark instead of the icon:
  ``images/PushCenter-logo.svg`` in GitHub's light theme and
  ``images/PushCenter-logo2.svg`` (white "Push") in the dark theme,
  using GitHub's ``#gh-light-mode-only`` / ``#gh-dark-mode-only``
  image fragments

.. _pushcenter-changelog-2026-12-06-site-flatpak:

Website: Flatpak download
----------------------------------------------------------------------

- ``site/index.html``: new "Other Linux (Flatpak)" download row with
  the ``flatpak install`` command and a note that the runtime comes
  from Flathub and the Flatpak keeps its own sign-in and history
- ``site/main.js``: fills in the newest ``.flatpak`` link and command
  from the latest release; the hero text mentions Flatpak
- Built-in fallback links (used without JavaScript or when the GitHub
  API is unreachable) now point at v0.1.1 instead of v0.1.0

.. _pushcenter-changelog-2026-12-05:

2026-12-05
======================================================================

.. _pushcenter-changelog-2026-12-05-v0-1-1:

Release 0.1.1
----------------------------------------------------------------------

- Version 0.1.1: the Flatpak sandbox support, Flatpak bundle, AUR
  package and metainfo additions below; released with a ``.flatpak``
  alongside the ``.deb``, ``.rpm``, Windows and macOS builds
- Not submitted to Flathub: its policy forbids AI-generated manifests
  and AI-opened submissions, requires disclosure of AI-generated code,
  and generally rejects very new projects. Removed
  ``flathub-manifest.sh`` and the Flathub lint step accordingly
- AUR package updated to 0.1.1, with a 0BSD ``LICENSE`` for the
  packaging files and an obfuscated maintainer address, per the AUR
  submission guidelines; rebuilt and tested in clean Arch
- AUR account registration is paused, so the package is not published
  yet. A daily watcher on brad-pf-laptop (outside this repo; see
  ``TODO.rst``) notifies Brad when Arch announces it has reopened

.. _pushcenter-changelog-2026-12-05-flatpak:

Flatpak
----------------------------------------------------------------------

- ``packaging/flatpak/``: manifest on the GNOME 51 runtime with an
  offline Cargo build; ``cargo-sources.py`` (standard library) writes
  ``cargo-sources.json`` from ``Cargo.lock``
- Packages workflow builds, installs and runs a ``.flatpak`` bundle in
  Flathub's builder container and attaches it to releases; CI fails if
  ``cargo-sources.json`` is out of date with ``Cargo.lock``
- Sandbox support in the app: panel icon registers without a bus name
  under Flatpak; Start at Login uses the Background portal there
- Metainfo: source link, brand colours, input and display
  requirements, release description
- AUR: ``packaging/aur/PKGBUILD`` and ``.SRCINFO`` build ``pushcenter``
  from the release source; tested in a clean Arch container (build,
  tests, ``namcap``, install, run). ``!lto`` (makepkg's C LTO breaks the
  aws-lc link) and ``!debug`` (binary is already stripped)
- Flathub linter runs in CI: manifest clean; the repo's only findings
  are the screenshot/icon mirroring Flathub's build service performs
- ``images/PushCenter-logo2.svg``: logo variant for dark backgrounds

.. _pushcenter-changelog-2026-12-05-website:

Website
----------------------------------------------------------------------

- Project website in ``site/`` published to GitHub Pages at
  https://stancel.github.io/PushCenter/ by ``.github/workflows/pages.yml``
- Hero with animated example notifications; screenshot, features,
  install caveats, per-platform downloads with copyable commands; reads
  the latest release from the GitHub API and highlights the visitor's
  platform, falling back to the v0.1.0 links
- Self-hosted Atkinson Hyperlegible Next font (SIL OFL), no third-party
  requests; light and dark colour schemes; reduced motion respected
- README and the repository's Website field link to the site
- Website footer: "Built by Brad Stancel" linking to
  https://bradstancel.com, plus ``rel="author"`` and schema.org
  ``SoftwareApplication`` data naming the author, with stable ``@id``
  values (``https://stancel.github.io/PushCenter/#software`` and
  ``https://bradstancel.com/#person``, matching bradstancel.com)
- ``site/sitemap.xml`` (``<lastmod>`` set at build time from git),
  ``site/robots.txt`` (inert under ``/PushCenter/``, ready for a custom
  domain) and an IndexNow key file; site submitted to IndexNow (Bing and
  partner engines)
- Release notes link to the website: added to the published v0.1.0
  notes and to the template in ``packages.yml`` for future releases
- v0.1.0 released (2026-12-05): ``.deb``, ``.rpm``, experimental
  Windows installer and macOS ``.dmg``

.. _pushcenter-changelog-2026-12-05-packaging:

Packaging, CI and New Icon
----------------------------------------------------------------------

- New app icon and logo from ``images/`` (SVG, 1024 px PNG); the icon is
  the launcher/app icon and is shown at the top of the README
- GitHub Actions: ``ci.yml`` (fmt, clippy, tests, rstcheck) and
  ``packages.yml`` (``.deb`` on Ubuntu 24.04, ``.rpm`` in Fedora 42,
  experimental Windows installer and macOS ``.dmg``; draft release with
  ``SHA256SUMS`` on ``v*`` tags; manual runs attach packages to the run)
- ``cargo-deb`` and ``cargo-generate-rpm`` metadata; AppStream metainfo;
  icon PNGs rendered at build time (``packaging/scripts/``)
- Windows (MSYS2 + Inno Setup) and macOS (``.app`` + ``.dmg``, ad-hoc
  signed) bundle scripts; the app locates bundled GTK data and fills in
  the image-loader list at startup
- Portability: Keychain / Credential Manager via the ``keyring`` crate
  off Linux; panel icon, launcher self-install and Start at Login are
  Linux-only; Windows release builds are GUI programs that reattach to
  a parent console for CLI use
- The app no longer writes a per-user launcher entry when a package
  installed one system-wide

.. _pushcenter-changelog-2026-12-05-gui:

Desktop App
----------------------------------------------------------------------

- ``pushcenter`` with no arguments starts a GTK 4.14 / libadwaita 1.5
  desktop app (``crates/pushcenter/src/gui/``): sidebar of views and
  apps, day-grouped message list with search, message detail with
  Pushover HTML and clickable links, emergency card and dialog,
  keyboard shortcuts, shortcuts window, About dialog, sign-in dialog
  with two-factor and device-name retry, sign out
- GNotifications with Mark Read / Open Link / Acknowledge buttons,
  priority mapping, burst summary, Do Not Disturb (emergencies still
  alert), withdrawn when read
- Panel icon via ``ksni``: Cairo-drawn bell, unread count as Ayatana
  label, menu with newest unread, Mark All Read, Do Not Disturb, Quit
- Runs in the background when the window closes; *Start at Login*
  writes an XDG autostart entry (``--hidden``); ``--demo`` mode with
  sample data for screenshots and UI testing
- Installs its launcher entry (needed for GNOME notifications) and icon
  into ``~/.local/share`` on start; registers the icon with GTK directly
- Core: ``Query.min_priority``; acknowledging marks every repeat of an
  emergency (same receipt) acknowledged; new ``icons`` cache used by
  the engine before reporting messages
- Fixed during off-screen testing: header callback borrow panic, stale
  pointer grab from rebuilding rows inside click handlers (rebuilds now
  deferred to idle), opening the window auto-marking the first message
  read, link markup failing validation, cramped panes
- Moved the launcher entry to ``crates/pushcenter/data/``; systemd unit
  is now documented as headless-only
- Cargo build output moved to ``/var/tmp/cargo-target/pushcenter`` via a
  git-ignored ``.cargo/config.toml`` (keeps it out of the synced home
  directory)
- README screenshots (demo data) in ``docs/images/``

.. _pushcenter-changelog-2026-12-05-core:

Networking Core and CLI
----------------------------------------------------------------------

- Split into a Cargo workspace: ``crates/pushcenter-core`` (library)
  and ``crates/pushcenter`` (binary)
- ``api``: login with two-factor (HTTP 412), device registration
  (``os=O``), message download, delete-through-id, emergency receipt
  acknowledgement, icon download; descriptive ``User-Agent``;
  path-safe ids; errors never carry the secret
- ``push``: WebSocket login and ``#``/``!``/``R``/``E``/``A`` frame
  handling with a keep-alive watchdog
- ``store``: SQLite history (0600 file in a 0700 dir) with read state,
  filters, search, per-app summary, pending acks, prune
- ``secrets``: session in the Secret Service keyring via ``oo7``
- ``engine``: catch-up, listen, store-then-delete sync, reconnect with
  exponential backoff and jitter, stop reasons for dead sessions
- CLI: ``login``, ``logout``, ``status``, ``listen``, ``sync``,
  ``list``, ``apps``, ``show``, ``read``, ``unread``, ``ack``
- Tests: 38 offline (unit, wiremock API, engine against a local
  WebSocket server) plus 2 ignored live tests with a fake session
- Verified against live Pushover: a dead session is HTTP 403 with
  ``"secret": "invalid"``; added explicit detection of that field
- systemd unit now runs ``pushcenter listen`` and does not restart on
  exit status 2 (user must sign in again)

.. _pushcenter-changelog-2026-12-05-init:

Project Initialization
----------------------------------------------------------------------

- Created project scaffold under
  ``~/DevOps-Personal/Internal-Tools/PushCenter/`` as its own git repo
  (public at https://github.com/stancel/PushCenter, GPL-3.0-or-later)
- Named the project PushCenter ("PushCenter – Desktop Push
  Notifications") instead of the working name Desktop-Pushover-Client,
  because Pushover's Open Client guidelines forbid "Pushover" in a
  client's name
- Created ``CLAUDE.md`` with purpose, hard constraints (naming, secrets,
  read-sync limit), machine details, key commands, troubleshooting
- Created ``README.rst`` with overview, how it works, deployment, key
  commands, file structure, contributing and licence
- Created ``CHANGELOG.rst`` (this file)
- Created ``TODO.rst`` with prioritized task list
- Created ``.gitignore`` (Rust ``target/``, secrets backstops, IDE files)
- Created ``docs/architecture.rst`` with the UI and system design
- Created ``LICENSE`` (GPL-3.0 text)
- Created Rust crate skeleton (``Cargo.toml``, ``src/main.rs``) that
  builds and passes one test
- Created draft ``packaging/systemd/pushcenter.service`` (user unit) and
  ``packaging/desktop/io.github.stancel.PushCenter.desktop``
- Created ``screenshots/`` directory (git-ignored)
