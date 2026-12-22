# App sessions

A launched app fills the bottom panel above a Home and Overview strip. The game screen keeps a right-edge dock of apps that are still running. Overview browses those apps and asks them to close.

## Sub-features

- `session-launch` opens the app on the bottom screen and closes the controls sheet.
- `session-home` returns to the game artwork and leaves the app running.
- `session-dock` resumes a running app from its dock icon.
- `session-overview` browses running apps, resumes a preview, and closes one app or all of them.

## How to get to it (user POV)

- From Apps, tap an app. On success the controls sheet closes and the app sits above the strip.
- Tap the circle in the strip to return to the game artwork.
- On the game artwork, tap a dock icon to resume that app.
- Tap the square to open Overview. The window title is `Armada View - Overview`. Use the arrows to bring an app to the center. Tap the center preview to resume it or its × to request a close.
- **Close all** requests one window close at a time. Respond to any save prompt before expecting the next window to close. Home or Overview cancels the remaining requests.

## Driving it with the app-session check

Preconditions:

- `cargo xtask ci` runs the in-process session tests. It does not open this screen.
- The protocol smoke needs a Gamescope binary built with the app-session patches, plus Xwayland, Vulkan, and FFmpeg. It does not use the host display.
- The dock, Overview, and strip require `armada-bottom-gamescope.service` running the patched Gamescope with app sessions enabled. On R1, turn on **Bottom Screen** in Armada Control. View starts automatically. The Flatpak cannot launch host apps.

- **Ordering and touch targets.** Run `cargo xtask ci`. Its tests check browse order, which app stays selected as others close, the Home and Overview corner targets, and the protocol client against a stand-in socket.
- **Compositor protocol.** Run `python3 scripts/verify-app-sessions.py smoke --gamescope <path> --switches 80` as a regular user. It uses test windows and a test strip on private displays. Look for `Private Gamescope app-session smoke passed.` and captures under `target/verify-evidence/gamescope-app-sessions-*/`.
- **On a device.** Follow [the device steps](../../../../integration/gamescope/README.md). `cargo xtask ci` does not run them.

## Gotchas

- Xvfb has no `armada_session_manager_v1`. The Apps recorder stops at `COULD NOT OPEN ON BOTTOM SCREEN` and never shows the dock.
- If the smoke reports `Expected the opt-in session manager at v1`, the supplied Gamescope did not expose the required protocol. Check the patched build before testing the shell.
- The patch check needs Armada's Gamescope tree. A missing tree is not a failure of this shell.
- Test Home and Overview with touch and with a pointer. A drag that starts inside the app and ends on the strip should leave the app open.
- Close sends a normal window close. Answer a save dialog in the app. The dock entry remains until the window unmaps.
