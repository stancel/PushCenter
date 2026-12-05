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
buttons call back into the app. Title is the message title, or the app
name when there is none; body is the message; icon is the sending app's
cached Pushover icon.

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
     - Normal popup. Buttons: **Mark read**, **Open link** (if a URL
       is present). Clicking the body opens the message in the window.
   * - 1
     - High-priority popup (``Urgent``), stays until dismissed.
   * - 2
     - Emergency: popup plus an always-on-top alert window with one
       large **Acknowledge** button. Acknowledging calls the receipts
       API, which stops the retries on every device. Closing the window
       without acknowledging does not acknowledge.

.. _pushcenter-architecture-ui-tray:

Tray Icon
----------------------------------------------------------------------

A StatusNotifierItem (works with the AppIndicator extension Ubuntu
enables by default). The icon carries an unread badge and a dot for
connection trouble. Menu:

- the five newest unread messages (click to open)
- **Mark all read**
- **Do not disturb** (keep collecting, no popups)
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

- **Sidebar:** All, Unread, Emergency, then one row per sending app with
  its icon and unread count.
- **List:** grouped by day, unread shown bold with a dot, priority shown
  by an accent stripe. Live search over title, body and app.
- **Detail:** full message (Pushover's HTML subset rendered as Pango
  markup), sender, time, link button, copy, mark unread, delete.
- Collapses to one pane on narrow windows.
- Follows the system light/dark style and accent colour.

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
   * - ``o`` / ``Enter``
     - Open the message's link
   * - ``Ctrl+F`` or ``/``
     - Search
   * - ``Delete``
     - Delete from local history
   * - ``Ctrl+W``
     - Hide window (keeps running)

.. _pushcenter-architecture-ui-setup:

First-Run Setup
----------------------------------------------------------------------

An ``AdwDialog`` with three steps: sign in (email, password), two-factor
code (only if Pushover answers HTTP 412), device name (default
``pushcenter-<hostname>``, ``[A-Za-z0-9_-]``, up to 25 characters). It
explains the licence requirement and states that PushCenter is an
unofficial client. The password is used once and dropped.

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
   * - ``pushcenter`` (GTK app)
     - next
     - GTK4 + libadwaita UI (``gtk4``, ``libadwaita`` crates, features
       capped at GTK 4.14 / libadwaita 1.5), notifications, actions.
       Needs ``libgtk-4-dev`` and ``libadwaita-1-dev`` installed.
   * - tray
     - next
     - StatusNotifierItem via ``ksni`` (pure D-Bus, no GTK3).

Background networking runs on a Tokio runtime in its own thread and talks
to the GTK main loop over a channel; the UI never blocks on the network.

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
     - ``~/.cargo/bin/pushcenter``
   * - Desktop entry
     - ``packaging/desktop/``
     - ``~/.local/share/applications/``
   * - ``pushcenter.service`` (user unit)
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
   * - Settings (DND, popups per priority, history retention)
     - ``$XDG_CONFIG_HOME/pushcenter/config.toml``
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
