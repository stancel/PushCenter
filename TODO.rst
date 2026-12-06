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

- Pushover support asked (2026-12-05, with the branding and listing
  questions) whether Open Clients can dismiss a message on the user's
  other devices (the API docs mention ``umid`` for "cross-device
  notification dismissal sync" but document no endpoint). Awaiting a
  reply
- If not possible, keep the README wording that "mark read" is local to
  this device; acknowledging emergency messages does sync
- Buy or confirm a Pushover for Desktop licence for the Open Client
  device (30-day trial starts at device registration)

.. _pushcenter-todo-high-core:

Core Client (No UI)
----------------------------------------------------------------------

Done 2026-12-05 (see ``CHANGELOG.rst``). Remaining:

- ``pushcenter login`` and ``listen`` run against Brad's account
  (2026-12-05). Still to confirm: ``R`` handling and an emergency
  ``ack`` end to end
- Learn Pushover's real keep-alive interval from a live session and tune
  ``DEFAULT_KEEPALIVE_TIMEOUT`` (150 s)
- History retention setting using ``Store::prune_before`` (the store
  call exists; no setting or UI yet)

.. _pushcenter-todo-high-ui:

Desktop UI
----------------------------------------------------------------------

Built 2026-12-05 (see ``CHANGELOG.rst``). Remaining:

- Brad: in daily use on brad-pf-laptop from the v0.1.0 ``.deb`` with
  *Start at Login* on (2026-12-05). Still to check: notification
  buttons, panel icon and count, the emergency alert
- Verify the panel icon's look on the real top bar (only drawn and
  tested off-screen so far)
- Check notification click-through when the window is hidden
- Optional: a light-panel variant of the panel icon (it is drawn for
  GNOME's dark top bar)

.. _pushcenter-todo-high-deploy:

Deploy to Target Locations
----------------------------------------------------------------------

- Done 2026-12-05: v0.1.0 ``.deb`` installed (``/usr/bin/pushcenter``),
  *Start at Login* on
- Upgrade to the v0.1.1 ``.deb`` (the laptop still has 0.1.0)
- Run it for a week alongside the phone

.. _pushcenter-todo-medium:

Medium Priority
======================================================================

.. _pushcenter-todo-medium-ci:

CI and Release
----------------------------------------------------------------------

CI and package workflows built 2026-12-05. Remaining:

- Keep the website's fallback download links (``site/index.html``,
  now v0.1.1) current on each release; the page normally takes the
  latest release from the GitHub API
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

- Done: the panel icon shows connection state (connecting, connected,
  offline, signed out) and the window shows a banner with *Sign In* or
  *Reconnect* when the session stops
- Send a desktop notification once when the session is lost (``E`` or
  ``A`` frame), for when the window is hidden

.. _pushcenter-todo-low:

Low Priority
======================================================================

.. _pushcenter-todo-low-enhancements:

Future Enhancements
----------------------------------------------------------------------

- Play the message's Pushover sound (cached), honour quiet hours
- Rules: per-app mute, keyword highlight, auto-mark-read
- Windows and macOS front ends (contributors welcome)
- A Preferences dialog (history retention, see above)

.. _pushcenter-todo-low-writings:

Publish to Writings Documentation Hub
----------------------------------------------------------------------

- Once usable, write a short guide under ``~/Writings/Linux/`` and
  publish to writings.bradstancel.com
