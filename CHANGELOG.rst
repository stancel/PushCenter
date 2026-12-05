.. _pushcenter-changelog:

######################################################################
Changelog
######################################################################

.. _pushcenter-changelog-2026-12-05:

2026-12-05
======================================================================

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
