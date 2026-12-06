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

Done 2026-12-05 (see ``CHANGELOG.rst``). Remaining:

- Brad: run ``pushcenter login`` and ``pushcenter listen`` against his
  account; confirm real messages, ``R`` handling, and an emergency
  ``ack`` end to end
- Learn Pushover's real keep-alive interval from a live session and tune
  ``DEFAULT_KEEPALIVE_TIMEOUT`` (150 s)
- Icon cache in ``$XDG_CACHE_HOME/pushcenter/icons`` (API call exists)
- History retention setting using ``Store::prune_before``

.. _pushcenter-todo-high-ui:

Desktop UI
----------------------------------------------------------------------

Built 2026-12-05 (see ``CHANGELOG.rst``). Remaining:

- Brad: first real run on brad-pf-laptop. Stop ``pushcenter listen``
  first, then ``cargo install --path crates/pushcenter`` and run
  ``pushcenter``. Check: notifications appear (and their buttons work),
  panel icon and count, emergency alert, *Start at Login*
- Verify the panel icon's look on the real top bar (only drawn and
  tested off-screen so far)
- Check notification click-through when the window is hidden
- Optional: a light-panel variant of the panel icon (it is drawn for
  GNOME's dark top bar)

.. _pushcenter-todo-high-deploy:

Deploy to Target Locations
----------------------------------------------------------------------

- ``cargo install --path crates/pushcenter`` to ``~/.cargo/bin/pushcenter``
  (launcher entry and icon are installed by the app on start)
- Turn on *Start at Login* from the main menu
- Run it for a week alongside the phone

.. _pushcenter-todo-medium:

Medium Priority
======================================================================

.. _pushcenter-todo-medium-ci:

CI and Release
----------------------------------------------------------------------

CI and package workflows built 2026-12-05. Remaining:

- Keep the website's version fallbacks (``site/index.html`` v0.1.0
  links) current, or accept the API lookup as the source of truth
- Windows: verify on a real machine (notifications, keyring, installer,
  start at sign-in); notification-area icon; code signing
- macOS: verify on a real Mac; menu-bar icon; Developer ID signing and
  notarization (needs an Apple Developer account); Intel build
- Flathub, only if wanted later and done by Brad by hand. Flathub's
  Generative AI policy
  (https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy)
  forbids AI-generated or AI-assisted manifests (even disclosed) and
  AI-opened or AI-automated submission PRs, and requires disclosing
  AI-generated code with its extent; it also generally rejects projects
  without meaningful history. Brad would write the Flathub manifest
  himself, disclose that most of PushCenter is AI-generated, and wait
  until the project has a release history and real users
- AUR: create the ``pushcenter`` package from ``packaging/aur/`` (needs
  Brad's AUR account and SSH key); bump ``pkgver``/``sha256sums`` and
  ``.SRCINFO`` on each release. AUR registration was paused on
  2026-12-05; a daily watcher on brad-pf-laptop
  (``~/.local/share/aur-registration-watch/``, user timer
  ``aur-registration-watch.timer``) notifies Brad's phone when Arch news
  or aur-general announces it reopened, and stops itself after 90 days
- Secret-scanning step (gitleaks) on every push and PR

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
- History retention setting and a Preferences dialog
- Notification sound per Pushover ``sound`` (cached download)

.. _pushcenter-todo-low-writings:

Publish to Writings Documentation Hub
----------------------------------------------------------------------

- Once usable, write a short guide under ``~/Writings/Linux/`` and
  publish to writings.bradstancel.com
