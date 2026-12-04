# Ambient mode

The presenting panel turns black after a period without input. A cached game logo stays visible in very dark grayscale. A tap, a left click, or a key press restores the active display.

## Sub-features

- `ambient-logo` replaces the hero and caption with the dimmed game logo on black.
- `ambient-wake` restores the active display on input.
- `ambient-black` shows a fully black frame when the selected game has no logo.

## How to get to it (user POV)

- Leave the Game screen idle, or open **Settings**, **Displays**, **Ambient mode**, then **Preview ambient wake**.
- Tap the panel, left-click, or press a key in the window to wake it. Pointer movement alone does not wake it.

## Driving it with cargo xtask

Preconditions:

- Start with no stamped instance and a WGPU adapter. The Ambient fixture uses a seven-second timeout.

- **Select a game and wait.** Run `cargo xtask verify --feature ambient-mode`. The drive captures the hero and color test logo, then waits for `Armada View - 424242 (ambient)` and captures the dimmed logo.
- **Wake the display.** The drive sends keyboard input and checks that the hero and color logo return. It also wakes a black frame with a mouse click.
- **Read the evidence.** Open `target/verify-evidence/ambient-mode/active-and-ambient.png` for the side-by-side capture. The `active`, `ambient`, `awake`, and `black` captures each have a PNG and a title file.

## Gotchas

- The idle timeout applies on the Game screen. The Settings preview closes the controls before showing Ambient mode.
- Entry moves the logo to center and fades it for about 1.5 seconds. The capture is the settled black frame.
- The drive checks mouse and keyboard input on Xvfb. Physical touch needs a run on the device.
