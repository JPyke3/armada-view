# Ambient mode

The presenting panel turns black after a period without input. A cached game logo stays visible in very dark grayscale. Window input restores the active display.

## Sub-features

- `ambient-logo` replaces the hero and caption with the dimmed game logo on black.
- `ambient-wake` restores the active display on input.
- `ambient-black` shows a fully black frame when the selected game has no logo.

## How to get to it (user POV)

- Leave Armada View idle while the bottom screen is presenting.
- Touch the panel, move the pointer, or press a key in the window to wake it.

## Driving it with cargo xtask

Preconditions:

- Run `cargo xtask launch --fixture ambient-mode` and `cargo xtask doctor`.
- The fixture sets `ARMADA_VIEW_AMBIENT_SECONDS` to seven seconds.

- **Select a game and wait.** Run `cargo xtask drive ambient-mode`. The drive captures the hero and color test logo, then waits for `Armada View - 424242 (ambient)` and captures the dimmed logo.
- **Wake the display.** The drive sends keyboard input and checks that the hero and color logo return. It also wakes a black frame with a mouse click.
- **Read the evidence.** Open `target/verify-evidence/ambient-mode/active-and-ambient.png` for the side-by-side capture. The `active`, `ambient`, `awake`, and `black` captures each have a PNG and a title file.

## Gotchas

- The fixture begins without a selected game. If you leave the fixture idle before starting the drive, its title may already end in `(ambient)`.
- The drive checks mouse and keyboard input on Xvfb. Physical touch needs a run on the device.
