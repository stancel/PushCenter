.. _pushcenter:

######################################################################
PushCenter – Desktop Push Notifications
######################################################################

Read, search and dismiss your push notifications on the Linux desktop,
without reaching for your phone.

.. note::

   PushCenter is an **unofficial Pushover Open Client**. It is not
   released, endorsed or supported by Pushover. You need your own
   Pushover account and a `Pushover for Desktop licence
   <https://pushover.net/clients/desktop>`_ to use it; create an account
   and buy a licence at https://pushover.net/.

**Status:** the networking core and a command-line client work: you can
sign in, receive messages in real time, and read, search and acknowledge
them in a terminal. The desktop window, tray icon and popups are next.
See ``TODO.rst``.

.. _pushcenter-overview:

Overview
======================================================================

PushCenter registers your computer as a device on your Pushover account,
listens for new messages in real time, and shows each one as a native
desktop notification. Every message also goes into a searchable history
window with per-app filtering, so you can read it, open its link, mark it
read, or acknowledge an emergency alert from the keyboard.

It targets Ubuntu 24.04 LTS with GNOME first. Windows and macOS are
welcome as contributions later.

.. _pushcenter-how-it-works:

How It Works
======================================================================

#. **First run:** a setup dialog asks for your Pushover email, password
   and (if enabled) two-factor code, logs in once, registers a device,
   and stores only the session secret and device id in your desktop
   keyring. Your password is never saved.
#. **Catch-up:** pending messages are downloaded into the local history
   (without a burst of popups) and deleted from Pushover's servers for
   this device.
#. **Listen:** a WebSocket to ``wss://client.pushover.net/push`` signals
   new messages; PushCenter downloads them, raises a notification and
   updates the unread count on the tray icon.
#. **Act:** mark read, open the URL, copy the text, or acknowledge an
   emergency-priority message (which stops the alert on all your
   devices).

.. important::

   Marking a message read in PushCenter does **not** clear it from your
   phone. Pushover's public Open Client API only manages messages per
   device. Emergency-priority acknowledgements are the exception.

.. _pushcenter-key-scripts:

Key Scripts
======================================================================

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Component
     - Purpose
   * - ``pushcenter``
     - The client. Today a command-line tool (``login``, ``listen``,
       ``list``, ``show``, ``read``, ``ack`` ...); the desktop window,
       tray icon and notifications come next
   * - ``pushcenter-core``
     - Library crate: Pushover API client, real-time WebSocket listener,
       SQLite history, keyring storage and the reconnecting engine
   * - ``packaging/systemd/pushcenter.service``
     - systemd user unit that starts PushCenter with your desktop session
   * - ``packaging/desktop/io.github.stancel.PushCenter.desktop``
     - Application launcher entry

.. _pushcenter-deployment:

Deployment
======================================================================

Build from source with a current stable Rust toolchain:

.. code-block:: bash

   cargo install --path crates/pushcenter
   cp packaging/desktop/io.github.stancel.PushCenter.desktop \
      ~/.local/share/applications/
   cp packaging/systemd/pushcenter.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   systemctl --user enable --now pushcenter.service

Run ``pushcenter login`` once before enabling the service. Packaged
builds (``.deb``, Flatpak) are planned.

.. _pushcenter-key-commands:

Key Commands
======================================================================

.. code-block:: bash

   pushcenter login            # sign in, register this computer
   pushcenter listen           # stay connected, print arrivals
   pushcenter list --unread    # unread messages, newest first
   pushcenter show ID          # full message (marks it read)
   pushcenter read --all       # mark everything read
   pushcenter ack ID           # acknowledge an emergency message
   pushcenter status           # sign-in state and unread count
   pushcenter logout           # forget the session on this computer

Development:

.. code-block:: bash

   cargo build
   cargo test                                   # mock servers, offline
   cargo test -p pushcenter-core --test live -- --ignored   # real servers, fake session
   cargo clippy --all-targets -- -D warnings
   systemctl --user status pushcenter.service
   journalctl --user -u pushcenter.service -f

.. _pushcenter-file-structure:

File Structure
======================================================================

.. code-block:: text

   PushCenter/
   ├── Cargo.toml              # workspace
   ├── LICENSE                 # GPL-3.0
   ├── README.rst
   ├── CHANGELOG.rst
   ├── TODO.rst
   ├── CLAUDE.md               # notes for Claude Code sessions
   ├── .gitignore
   ├── crates/
   │   ├── pushcenter-core/    # library: api, push, store, secrets, engine
   │   │   ├── src/
   │   │   └── tests/          # api.rs, engine.rs (mock), live.rs (ignored)
   │   └── pushcenter/         # binary: CLI now, GTK UI next
   │       └── src/main.rs
   ├── packaging/
   │   ├── desktop/io.github.stancel.PushCenter.desktop
   │   └── systemd/pushcenter.service
   ├── docs/
   │   └── architecture.rst
   └── screenshots/            # local only, git-ignored

.. _pushcenter-contributing:

Contributing
======================================================================

Issues and pull requests are welcome, especially Windows and macOS
support. Never include real Pushover credentials, secrets, device ids or
message content in issues, tests or screenshots.

.. _pushcenter-license:

License
======================================================================

Copyright (C) 2026 Brad Stancel. PushCenter is free software under the
GNU General Public License, version 3 or (at your option) any later
version. See ``LICENSE``.

.. _pushcenter-related-projects:

Related Projects
======================================================================

- `Pushover Open Client API <https://pushover.net/api/client>`_: the
  protocol PushCenter implements.
