# Shell phase

Shell phase shows whether the bottom panel is ready to present. On a dual-screen profile with the panel on and the session awake, the panel reads `Waiting for bottom screen` until a valid bottom environment file signals readiness. If no game is running or selected after that, it reads `No game selected`, and the title is `Armada View - No game`.

## Sub-features

- `phase-waiting` shows the waiting phase when the bottom display has not been announced.
- `phase-ready` shows the Game screen after the bottom display is announced.

## How to get to it (user POV)

- Start armada-view while the bottom compositor environment is absent.
- Wait until the bottom compositor publishes `gamescope-secondary`.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `waiting` and title `Armada View - Waiting for bottom screen`.
- The runtime directory has no `armada-bottom-env` file before the drive.

- **Open the waiting panel.** Launch the waiting fixture. Run `cargo xtask launch --fixture waiting` and `cargo xtask doctor`. The title is `Armada View - Waiting for bottom screen`.
- **Signal bottom-display readiness.** Let the drive publish the bottom environment. Run `cargo xtask drive shell-phase`. The title becomes `Armada View - No game`.
- **Proof.** Read `target/verify-evidence/shell-phase/before.title.txt`, `before.png`, `after.title.txt`, and `after.png`. The before pair shows `Waiting for bottom screen`. The after pair shows `No game selected`, `Choose a game on the main screen.`, and the title `Armada View - No game`.

## Gotchas

- The fixture stays on Xvfb. It tests the change in the existing window, not a Wayland connection or a move to another display. On a device, the [hardware launch](../SKILL.md#launch) requires the bottom display before starting Armada View.
- Launch `presenting` and this drive fails closed, because the title is already `Armada View - No game`.
- The before screenshot must show `Waiting for bottom screen`. A dark window with only the title file is a failed capture.
- The after screenshot shows `No game selected` on the dark field. It does not show a hero.
