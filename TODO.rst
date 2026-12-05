.. _pushcenter-todo:

######################################################################
TODO
######################################################################

.. _pushcenter-todo-high:

High Priority
======================================================================

.. _pushcenter-todo-high-verify:

Verify the Read-Sync Question First
----------------------------------------------------------------------

- Ask Pushover support whether Open Clients can dismiss a message on
  the user's other devices (the API docs mention ``umid`` for
  "cross-device notification dismissal sync" but document no endpoint)
- If not possible, keep the README wording that "mark read" is local to
  this device; acknowledging emergency messages does sync
- Buy or confirm a Pushover for Desktop licence for the Open Client
  device (30-day trial starts at device registration)

.. _pushcenter-todo-high-core:

Core Client (No UI)
----------------------------------------------------------------------

- Split into a workspace: ``pushcenter-core`` (API, WebSocket, store)
  and ``pushcenter`` (GTK app)
- Login with email, password and 2FA (``users/login.json``, HTTP 412
  means a 2FA code is needed); register device (``os=O``)
- Store the session secret and device id in the Secret Service keyring;
  never on disk, never in logs
- Download, persist and delete messages
  (``messages.json``, ``update_highest_message.json``)
- WebSocket listener: handle ``#``, ``!``, ``R``, ``E``, ``A`` frames;
  reconnect with backoff only on drop and ``R``
- Emergency acknowledgement (``receipts/<receipt>/acknowledge.json``)
- Send a descriptive ``User-Agent`` on every request
- Unit tests with recorded, scrubbed API fixtures (no real data)

.. _pushcenter-todo-high-ui:

Desktop UI
----------------------------------------------------------------------

- Desktop notifications with actions (Open, Open link, Mark read)
- Tray icon with unread count and menu (StatusNotifierItem)
- GTK4 + libadwaita history window: app sidebar, message list, detail
  pane, search, keyboard shortcuts
- First-run setup dialog; About dialog with the "unofficial Pushover
  Open Client" statement
- Emergency-priority alert window that stays until acknowledged

.. _pushcenter-todo-high-deploy:

Deploy to Target Locations
----------------------------------------------------------------------

- ``cargo install --path .`` to ``~/.cargo/bin/pushcenter``
- Install the ``.desktop`` file and an app icon
- Implement ``--background`` and enable ``pushcenter.service``
  (user unit) with ``systemctl --user enable --now``
- Run it on Cybertron for a week alongside the phone

.. _pushcenter-todo-medium:

Medium Priority
======================================================================

.. _pushcenter-todo-medium-ci:

CI and Release
----------------------------------------------------------------------

- GitHub Actions: ``fmt``, ``clippy``, ``test`` on Ubuntu 24.04
- Secret-scanning step (gitleaks) on every push and PR
- Release builds: ``.deb`` via ``cargo-deb``, then Flatpak

.. _pushcenter-todo-medium-docs:

Complete Architecture Documentation
----------------------------------------------------------------------

- Keep ``docs/architecture.rst`` in step with the code
- Document every setting and failure mode (expired session, device
  disabled, licence lapsed, network loss)

.. _pushcenter-todo-medium-monitoring:

Monitoring
----------------------------------------------------------------------

- Show connection state in the tray (connected, reconnecting, signed
  out) and in the window header
- Notify once, locally, when the session is lost (``E`` or ``A`` frame)

.. _pushcenter-todo-low:

Low Priority
======================================================================

.. _pushcenter-todo-low-enhancements:

Future Enhancements
----------------------------------------------------------------------

- Play the message's Pushover sound (cached), honour quiet hours
- Rules: per-app mute, keyword highlight, auto-mark-read
- Windows and macOS front ends (contributors welcome)
- Optional CLI (``pushcenter list``, ``pushcenter read --all``)

.. _pushcenter-todo-low-writings:

Publish to Writings Documentation Hub
----------------------------------------------------------------------

- Once usable, write a short guide under ``~/Writings/Linux/`` and
  publish to writings.bradstancel.com
