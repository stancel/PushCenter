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

**Status:** early scaffold. The design is written down; the client is
not usable yet. See ``TODO.rst``.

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
     - The client: history window, tray icon, desktop notifications and
       the background listener (scaffold only so far)
   * - ``packaging/systemd/pushcenter.service``
     - systemd user unit that starts PushCenter with your desktop session
   * - ``packaging/desktop/io.github.stancel.PushCenter.desktop``
     - Application launcher entry

.. _pushcenter-deployment:

Deployment
======================================================================

Build from source with a current stable Rust toolchain:

.. code-block:: bash

   cargo install --path .
   cp packaging/desktop/io.github.stancel.PushCenter.desktop \
      ~/.local/share/applications/
   cp packaging/systemd/pushcenter.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   systemctl --user enable --now pushcenter.service

Packaged builds (``.deb``, Flatpak) are planned.

.. _pushcenter-key-commands:

Key Commands
======================================================================

.. code-block:: bash

   cargo build                                  # build
   cargo test                                   # tests
   cargo clippy --all-targets -- -D warnings    # lint
   cargo run -- --help                          # run
   systemctl --user status pushcenter.service   # service status
   journalctl --user -u pushcenter.service -f   # logs

.. _pushcenter-file-structure:

File Structure
======================================================================

.. code-block:: text

   PushCenter/
   ├── Cargo.toml
   ├── LICENSE                 # GPL-3.0
   ├── README.rst
   ├── CHANGELOG.rst
   ├── TODO.rst
   ├── CLAUDE.md               # notes for Claude Code sessions
   ├── .gitignore
   ├── src/
   │   └── main.rs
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
