# Gamescope app sessions

Armada View uses an opt-in Wayland protocol on Armada's bottom Gamescope. The compositor owns the selected app window and the size of the space it can use. Armada View owns the launch list, dock, and Overview. It does not start another compositor.

## Build into Armada

[The R1 image](https://github.com/JPyke3/armada/tree/238912df6bf31b2faa87620f182baf7cd5a82747/packages/gamescope) adds patches `0048-armada-app-session-control.patch` and `0049-armada-app-session-strip.patch` to `packages/gamescope/patches/`, and installs `50-armada-view-sessions.conf` for `armada-bottom-gamescope.service` only. Build that Gamescope package and the Armada image with the Armada repository's build commands.

Armada View checks the peer of the bottom display socket before binding `armada_session_manager_v1`. On an image without the protocol, the shell still shows game artwork and settings. App launches report that this Gamescope does not provide app sessions. They do not fall back to the primary display.

## Check a development build

Run `python3 scripts/verify-app-sessions.py patch-check --source /path/to/prepared-gamescope --patch-dir /path/to/armada/packages/gamescope/patches` against the pinned Gamescope source prepared through Armada patch `0047`.

Run `python3 scripts/verify-app-sessions.py smoke --gamescope /path/to/built/gamescope` to verify the protocol, rendered strip, and graceful close in a private headless Gamescope. The test needs Xwayland, Vulkan, and FFmpeg. It writes captures under `target/verify-evidence/`.

## Verify on a device

Start native Armada View with `armada-run-bottom` in place of the Plasma Mobile bottom session. Open Konsole and Dolphin. Confirm that their content fills the area above the controls strip and that no content is under either button. Touch the bottom of each app's usable area and each control separately. Check the upper display during launch, switching, and closing. The Home and Overview buttons in the app strip use touch; mouse routing to the strip is not implemented. Test a close confirmation before accepting it. Repeat on a device with a different lower-panel orientation.
