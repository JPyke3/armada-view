# Panel tap

Panel tap counts one press on the second-screen panel. The phase stays `On bottom screen`.

## Sub-features

- `tap-counts` advances the visible tap count from 0 to 1.
- `tap-keeps-phase` leaves the phase on `On bottom screen`.

## How to get to it (user POV)

- Look at the panel while it reads `On bottom screen`.
- Tap the panel once.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `presenting` and title `Armada View - On bottom screen`.
- The title does not contain `tap` before the drive.

- **Show the presenting panel.** Launch the presenting fixture. Run `cargo xtask launch --fixture presenting` and `cargo xtask doctor`. The title is `Armada View - On bottom screen`.
- **Tap once.** Click the center of the panel. Run `cargo xtask drive shell-tap`. The title becomes `Armada View - On bottom screen - 1 tap`.
- **Proof.** Read `target/verify-evidence/shell-tap/tapped.title.txt` and `tapped.png`. Both show `On bottom screen` and `Taps: 1`.

## Gotchas

- The harness click is an XTEST pointer event at the window center. It is the stand-in for a tap on the bottom touchscreen. A pass here does not show that gamescope delivered a touch.
- Xvfb has no window manager. Activating the window with `_NET_ACTIVE_WINDOW` fails. The drive clicks by root coordinates.
- A second tap would show `2 taps`. Drive the feature once per launch.
