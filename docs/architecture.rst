.. _pushcenter-architecture:

######################################################################
Architecture
######################################################################

.. _pushcenter-architecture-overview:

Overview
======================================================================

PushCenter is a single Rust binary that is three things at once:

- a **background listener** that keeps a WebSocket open to Pushover and
  pulls new messages as they arrive;
- a **notifier** that turns each message into a native desktop
  notification and keeps an unread count on a tray icon;
- a **history window** for reading, searching and dismissing messages.

It is one ``GApplication`` (single instance, D-Bus activated), so
launching ``pushcenter`` while it runs just raises the window, and
notification actions route back into the running process.

Target first: Ubuntu 24.04 LTS, GNOME 46, Wayland or X11, GTK 4.14,
libadwaita 1.5. Nothing in the design is Ubuntu-specific beyond those
minimum versions.

.. _pushcenter-architecture-ui:

User Interface Design
======================================================================

The goal is that a message on the desktop never makes you reach for the
phone, and that dealing with it takes one keystroke.

.. _pushcenter-architecture-ui-notifications:

Desktop Notifications
----------------------------------------------------------------------

Sent as ``GNotification`` (``gio::Notification``), so they appear in
GNOME's notification list under PushCenter's name and icon, and their
buttons call back into the app as ``app.*`` actions. Title is the
message title, or the app name when there is none; the body is
``<app> · <text>``; the icon is the sending app's cached Pushover icon.
GNOME only displays a GApplication's notifications when a launcher entry
with its app id exists, which is why the app installs one on startup
(``gui/install.rs``). More than three new messages at once become one
summary notification (*N new messages*, with *Mark All Read*). Do Not
Disturb suppresses everything except emergencies. Reading, acknowledging
or deleting a message withdraws its notification.

.. list-table:: Pushover priority mapping
   :header-rows: 1
   :widths: 15 85

   * - Priority
     - Behaviour
   * - -2
     - No popup. History only; counts toward unread.
   * - -1
     - Popup with low priority (no sound, does not interrupt).
   * - 0
     - Normal popup. Buttons: **Mark Read**, **Open Link** (if a URL
       is present). Clicking the body opens the message in the window.
   * - 1
     - ``High`` priority popup.
   * - 2
     - Emergency: ``Urgent`` popup with **Acknowledge**, and the window
       is raised with an ``AdwAlertDialog`` (*Later* / *Acknowledge*).
       One dialog per receipt, however often Pushover repeats it.
       Acknowledging calls the receipts API, which stops the retries on
       every device, and marks every repeat acknowledged. *Later* does
       not acknowledge. (A true always-on-top window is not possible
       on Wayland, hence the dialog.)

.. _pushcenter-architecture-ui-tray:

Tray Icon
----------------------------------------------------------------------

A StatusNotifierItem via ``ksni`` (works with the AppIndicator extension
Ubuntu enables by default). The icon is drawn with Cairo: a light bell
for GNOME's dark top bar, dimmed when offline, signed out or in Do Not
Disturb, with a red dot when anything is unread. The unread count is the
Ayatana label beside the icon. Left click toggles the window. Menu:

- the five newest unread messages (click to open)
- **Mark All Read**
- **Do Not Disturb** (checkbox; same setting as the window menu)
- **Open PushCenter** / **Quit**

If no tray host is running, PushCenter still works; the window and
notifications are enough.

.. _pushcenter-architecture-ui-window:

History Window
----------------------------------------------------------------------

An ``AdwNavigationSplitView`` laid out in three panes:

.. code-block:: text

   +----------------+-----------------------------+------------------------+
   | All      (12)  | [search ...........]  [v]   | Backup finished        |
   | Unread    (3)  |-----------------------------| backup-bot · 14:02     |
   | Emergency      | Today                       |                        |
   |----------------|  * Backup finished   14:02  | All 6 containers are   |
   | backup-bot (4) |  * Deploy failed     13:40  | healthy. Took 4m 12s.  |
   | agent-hook (7) |    Disk 82% full     09:15  |                        |
   | grafana    (1) | Yesterday                   | [Open link] [Copy]     |
   |                |    ...                      | [Mark unread] [Delete] |
   +----------------+-----------------------------+------------------------+
     sidebar           message list                 detail

Built as an ``AdwOverlaySplitView`` (sidebar) around an
``AdwNavigationSplitView`` (list and detail). Breakpoints fold it to two
panes below 900 sp and one pane below 620 sp.

- **Sidebar:** All Messages, Unread, Emergency (count of pending
  acknowledgements), then one row per sending app with its icon (or
  initials avatar) and unread count.
- **List:** grouped by day (*Today*, *Yesterday*, date), unread shown
  bold with a dot, priority shown by a coloured stripe and a badge
  (*High*, *Emergency*, *Acknowledged*). Live search over title, body
  and app. Banner above the list for sign-in and connection problems;
  connection state as the header subtitle.
- **Detail:** sender, time, priority, emergency card with
  **Acknowledge**, title, body (Pushover's HTML subset and bare URLs
  turned into safe Pango markup by ``gui/markup.rs``), link button;
  header buttons for open link, toggle read, copy, delete.
- Follows the system light/dark style and accent colour.

**What marks a message read:** a click, Enter, ``j``/``k``, opening its
link, *Mark Read* on its notification, or the mark-all actions. Merely
selecting a row (GTK selects the first row when the list gets focus)
only shows it, so opening the window never marks anything read by
itself.

**Rebuilds are deferred.** The list and sidebar are rebuilt on an idle
callback, never inside an input handler: destroying a row while GTK is
still processing a click on it leaves a stale pointer grab.

.. list-table:: Keyboard shortcuts
   :header-rows: 1
   :widths: 25 75

   * - Key
     - Action
   * - ``j`` / ``k``
     - Next / previous message (opening a message marks it read)
   * - ``m``
     - Toggle read
   * - ``Shift+M``
     - Mark everything in the current view read
   * - ``o``
     - Open the message's link
   * - ``c``
     - Copy the message (title, text, link)
   * - ``a``
     - Acknowledge an emergency message
   * - ``Ctrl+F`` or ``/``
     - Search
   * - ``Delete``
     - Delete from local history
   * - ``Ctrl+W``
     - Hide window (keeps running)
   * - ``Ctrl+Q``
     - Quit
   * - ``Ctrl+?``
     - Shortcuts window

.. _pushcenter-architecture-ui-setup:

First-Run Setup
----------------------------------------------------------------------

An ``AdwDialog`` (``gui/setup.rs``): email, password and device name
(default ``pushcenter-<hostname>``, ``[A-Za-z0-9_-]``, up to 25
characters), then a two-factor step only if Pushover answers HTTP 412. If
registering the device fails (name taken), the user can change the name
and retry without the password. It explains the licence requirement and
states that PushCenter is an unofficial client. The password is cleared
from the field once used and never stored. Shown automatically on start
when no session is stored, and from *Sign In…* in the menu.

.. _pushcenter-architecture-ui-misc:

Background, Autostart, Demo
----------------------------------------------------------------------

- Closing the window hides it; the app holds itself open for the panel
  icon and notifications (*Keep Running in Background*, on by default).
  *Quit* in either menu, or ``Ctrl+Q``, exits.
- *Start at Login* writes ``~/.config/autostart/<app id>.desktop``
  running ``pushcenter --hidden``.
- Settings (Do Not Disturb, background) live in
  ``$XDG_CONFIG_HOME/pushcenter/settings.json``.
- ``pushcenter --demo`` runs with an in-memory store of made-up
  messages, a separate app id, and no keyring, engine, panel icon or
  notifications. Used for screenshots and UI testing.

.. _pushcenter-architecture-components:

Components
======================================================================

.. list-table::
   :header-rows: 1
   :widths: 30 15 55

   * - Module
     - Status
     - Responsibility
   * - ``pushcenter-core::api``
     - built
     - HTTPS client (``reqwest`` + rustls with system roots): login with
       2FA, device registration, message download, delete-through-id,
       receipt acknowledgement, icon download. Maps ``status: 0``
       replies to ``Error::Api`` and dead sessions to
       ``Error::SessionInvalid``.
   * - ``pushcenter-core::push``
     - built
     - WebSocket (``tokio-tungstenite`` + rustls): sends the login line,
       turns frames into ``NewMessages`` / ``Ended(reason)``, collapses
       repeated ``!``, keep-alive watchdog (150 s).
   * - ``pushcenter-core::store``
     - built
     - SQLite (``rusqlite``, bundled) history: idempotent insert, list
       with unread/app/search filters, read state, mark-all-read,
       pending emergency acks, per-app summary, prune.
   * - ``pushcenter-core::secrets``
     - built
     - ``CredentialStore`` trait; ``KeyringStore`` (``oo7``, Secret
       Service or Flatpak portal) and ``MemoryStore`` for tests.
   * - ``pushcenter-core::engine``
     - built
     - Catch-up, listen, sync, reconnect with exponential backoff and
       jitter (5 s to 5 min); reports ``EngineEvent`` on a channel and
       returns a ``StopReason`` when the user must act.
   * - ``pushcenter`` (CLI)
     - built
     - ``login``, ``logout``, ``status``, ``listen``, ``sync``,
       ``list``, ``apps``, ``show``, ``read``, ``unread``, ``ack``.
   * - ``pushcenter-core::icons``
     - built
     - App-icon cache in ``$XDG_CACHE_HOME/pushcenter/icons``; the
       engine fills it before reporting new messages.
   * - ``pushcenter::gui`` (``mod.rs``)
     - built
     - ``AdwApplication``: actions, engine lifecycle, notifications,
       emergency alerts, sign-in/out, tray wiring.
   * - ``gui::window``
     - built
     - The history window (GTK 4.14 / libadwaita 1.5 features).
   * - ``gui::setup``, ``gui::markup``, ``gui::install``,
       ``gui::config``, ``gui::demo``
     - built
     - Sign-in dialog; message text to safe Pango markup; launcher
       entry and icon; settings and autostart; demo data.
   * - ``gui::tray``
     - built
     - StatusNotifierItem via ``ksni`` (pure D-Bus, no GTK3), icon drawn
       with Cairo.

**Threads.** GTK runs on the main thread. The engine, keyring, HTTP calls
and tray service run on a multi-threaded Tokio runtime created in
``main``. The GUI awaits Tokio join handles from
``glib::spawn_future_local`` and drains the engine's event channel on the
main loop; widgets are only touched on the main thread. Everything the
user can do is an ``app.*`` action, so window buttons, notification
buttons, menus and shortcuts share one code path.

**Testing the UI.** ``pushcenter --demo`` under GTK's Broadway backend
(``gtk4-broadwayd :7`` then ``GDK_BACKEND=broadway BROADWAY_DISPLAY=:7``)
renders into a browser page, which headless Chrome via Playwright can
screenshot and drive without touching the real desktop. Keyboard input
is reliable there; consecutive mouse clicks are not (Broadway keeps the
first pointer grab; stock GTK apps show the same), so use one click per
fresh instance or keys.

.. _pushcenter-architecture-deployment-layout:

Deployment Layout
======================================================================

.. list-table::
   :header-rows: 1
   :widths: 40 30 30

   * - Component
     - Repo Path
     - Deployed Path
   * - ``pushcenter`` binary
     - ``crates/pushcenter/``
     - ``/usr/bin/pushcenter`` (``.deb`` / ``.rpm`` / AUR), or
       ``~/.cargo/bin/pushcenter`` (``cargo install``)
   * - Launcher entry, metainfo and icons
     - ``crates/pushcenter/data/``
     - ``/usr/share/applications/``, ``/usr/share/metainfo/``,
       ``/usr/share/icons/hicolor/`` (packages)
   * - Launcher entry and icon (``cargo install`` only; written by the
       app, skipped when a system entry exists)
     - ``crates/pushcenter/data/``
     - ``~/.local/share/applications/``,
       ``~/.local/share/icons/hicolor/scalable/apps/``
   * - Autostart entry (*Start at Login*)
     - generated
     - ``~/.config/autostart/io.github.stancel.PushCenter.desktop``
   * - ``pushcenter.service`` (optional, headless ``listen`` only)
     - ``packaging/systemd/``
     - ``~/.config/systemd/user/``

.. _pushcenter-architecture-configuration:

Configuration
======================================================================

.. list-table::
   :header-rows: 1
   :widths: 40 60

   * - Item
     - Location
   * - Session secret, device id
     - Desktop keyring (Secret Service), attribute
       ``application=pushcenter``. Never on disk.
   * - Settings (Do Not Disturb, keep running in background)
     - ``$XDG_CONFIG_HOME/pushcenter/settings.json``
   * - Message history
     - ``$XDG_DATA_HOME/pushcenter/messages.db``
   * - Icon and sound cache
     - ``$XDG_CACHE_HOME/pushcenter/``

The user key returned at login is not needed after registration and is
not stored.

.. _pushcenter-architecture-data-flow:

Data Flow
======================================================================

#. Start: read secret and device id from the keyring. If missing, show
   setup.
#. Catch-up: ``GET messages.json``, store everything as unread but
   report it as ``CaughtUp`` so the UI raises no popup storm, then
   ``POST devices/<id>/update_highest_message.json`` with the highest id.
#. Connect ``wss://client.pushover.net/push`` and send
   ``login:<device id>:<secret>\n``.
#. Frames: ``#`` keep-alive (watchdog resets); ``!`` run steps 5-6;
   ``R`` reconnect; ``E`` or ``A`` stop, mark signed out, ask the user.
#. Download new messages, fetch any uncached icons, store, notify.
#. Delete them server-side only after they are safely in SQLite, so a
   crash never loses a message.
#. User actions change local state only, except **Acknowledge**, which
   calls ``receipts/<receipt>/acknowledge.json``.

All HTTP calls send ``User-Agent: PushCenter/<version> (unofficial
Pushover Open Client; Linux; +<repo url>)`` and back off before retrying,
per Pushover's API guidelines.

.. _pushcenter-architecture-errors:

Error Handling
======================================================================

.. list-table::
   :header-rows: 1
   :widths: 35 65

   * - Condition
     - Engine behaviour
   * - Network failure, timeout, HTTP 5xx or 429
     - Retry with backoff; ``Disconnected`` event; resync after
       reconnecting so nothing sent meanwhile is missed.
   * - Socket closed, keep-alive timeout
     - Same as above.
   * - ``R`` frame
     - Reconnect after 1 s, then resync.
   * - Dead session (HTTP 401/403, ``"secret": "invalid"``, or an error
       naming an invalid secret/device)
     - Stop with ``StopReason::SessionInvalid``.
   * - ``E`` frame
     - Stop with ``StopReason::PermanentError``.
   * - ``A`` frame
     - Stop with ``StopReason::LoggedInElsewhere``.
   * - Database error, other 4xx
     - Stop with ``StopReason::Fatal``.

Observed from the live API (2026-12-05) with a fake session: both
``messages.json`` and ``update_highest_message.json`` answer HTTP 403
with ``{"secret":"invalid","errors":["secret is invalid"],"status":0}``,
and the WebSocket ends a fake login at once. ``tests/live.rs`` checks
this and is run by hand (``--ignored``).

Secrets never reach logs or error text: ``reqwest`` errors are stripped
of their URL (it carries ``secret=`` in the query), API errors keep only
Pushover's ``errors`` strings, and ``Session``'s ``Debug`` output is
redacted. Tests assert all three.

The CLI exits with status 2 when the engine stops for a reason the user
must fix; the systemd unit sets ``RestartPreventExitStatus=2`` so it does
not restart-loop on it.

.. _pushcenter-architecture-limits:

Known Limits
======================================================================

- **Read state is local.** The public Open Client API cannot dismiss a
  message on your phone. Only emergency acknowledgements sync.
- **One session per device.** Logging the same device in elsewhere
  closes this session (``A`` frame).
- **Licence.** Each Open Client device needs a Pushover for Desktop
  licence after a 30-day trial.
