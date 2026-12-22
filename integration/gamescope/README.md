# Gamescope app sessions

Armada View uses an opt-in Wayland protocol on Armada's bottom Gamescope. The compositor owns the selected app window and the size of the space it can use. Armada View owns the launch list, dock, and Overview. It does not start another compositor.

## Build into Armada

[The R1 image](https://github.com/JPyke3/armada/tree/fadbdf57290a9b3ffcfac94fefb371272e656000/packages/gamescope) adds session control in patch 0048, reserves a touch strip in 0049, and keeps its first frame when switching apps in 0050. Only `armada-bottom-gamescope.service` opts in through `50-armada-view-sessions.conf`.

Armada View checks the peer of the bottom display socket before binding `armada_session_manager_v1`. On an image without the protocol, the shell still shows game artwork and settings. App launches report that this Gamescope does not provide app sessions. They do not fall back to the primary display.

## Check a development build

Run `python3 scripts/verify-app-sessions.py patch-check --source /path/to/prepared-gamescope --patch-dir /path/to/armada/packages/gamescope/patches` against the pinned Gamescope source prepared through Armada patch `0047`.

Run `python3 scripts/verify-app-sessions.py smoke --gamescope /path/to/built/gamescope --switches 80` to verify the protocol, rendered strip, and graceful close in a private headless Gamescope. Each switch creates a new strip and checks every pixel after resuming. The test needs Xwayland, Vulkan, and FFmpeg. It writes captures under `target/verify-evidence/`.

## Verify on a device

In Game Mode, turn on **Bottom Screen** in Armada Control. Open Konsole and Dolphin from View. Confirm that each app fills the area above the controls strip. Touch the bottom of each app's usable area, then the Home and Overview buttons. These buttons require touch. Check the upper display during launch, switching, and closing. Test a close confirmation before accepting it. Repeat on a device with a different lower-panel orientation.
