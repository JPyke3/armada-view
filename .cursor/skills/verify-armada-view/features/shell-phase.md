# Shell phase

On a dual-screen device, the panel reads `Waiting for bottom screen` until the bottom compositor publishes a valid display. When the screen is awake and on, attachment opens the Game screen. With no game running or selected, it reads `No game selected` and the title is `Armada View - No game`.

## Sub-features

- `phase-waiting` shows the waiting phase for a dual-screen device whose bottom compositor is down.
- `phase-attach` opens the Game screen when the bottom display becomes available.

## How to get to it (user POV)

- Start armada-view while the bottom compositor environment is absent.
- Wait until the bottom compositor publishes `gamescope-secondary`.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `waiting` and title `Armada View - Waiting for bottom screen`.
- The runtime directory has no `armada-bottom-env` file before the drive.

- **Open the waiting panel.** Launch the waiting fixture. Run `cargo xtask launch --fixture waiting` and `cargo xtask doctor`. The title is `Armada View - Waiting for bottom screen`.
- **Attach the bottom compositor.** Let the drive publish the bottom environment. Run `cargo xtask drive shell-phase`. The title becomes `Armada View - No game`.
- **Proof.** Read `target/verify-evidence/shell-phase/before.title.txt`, `before.png`, `after.title.txt`, and `after.png`. The before pair shows `Waiting for bottom screen`. The after pair shows `No game selected`, `Choose a game on the main screen.`, and the title `Armada View - No game`.

## Gotchas

- In `armada-bottom-env`, `WAYLAND_DISPLAY` and `GAMESCOPE_WAYLAND_DISPLAY` must name the same nonempty display. A malformed file leaves the previous phase visible.
- If a Steam details page changes the expected no-game title, use the [isolated launch setting](../SKILL.md#launch).
- Launch `presenting` and this drive fails closed, because the title is already `Armada View - No game`.
- The before screenshot must show `Waiting for bottom screen`. A dark window with only the title file is a failed capture.
- The after screenshot shows `No game selected` on the dark field. It does not show a hero.
