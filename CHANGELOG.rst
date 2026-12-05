.. _pushcenter-changelog:

######################################################################
Changelog
######################################################################

.. _pushcenter-changelog-2026-12-05:

2026-12-05
======================================================================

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
