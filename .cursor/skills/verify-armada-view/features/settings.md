# Settings

Settings groups bottom-screen controls into Game profiles, Power profiles, Cooling, Input & lights, Displays, and System. Ambient mode can be configured locally. Device controls require Armada Control.

## Sub-features

- `settings-navigation` opens each group and uses **Back** to return one level.
- `settings-ambient` saves the idle timeout and previews Ambient mode.
- `settings-device-controls` edits fan curves, stick lighting, and bottom-screen brightness.

## How to get to it (user POV)

- Tap **Open controls**, then **Settings** in the footer. Tap a group to open it.
- Open **Displays**, then **Ambient mode**, to change the timeout or select **Preview ambient wake**.
- Open **Cooling** and choose **Edit fan curve** for the full-screen editor.
- Open **Input & lights** for **Stick lighting** on devices with RGB support. **Displays** offers **Bottom display brightness** when the lower panel is active and supports brightness changes.

## Driving it with cargo xtask

Preconditions:

- Start with no stamped instance and a WGPU adapter. For the expanded walkthrough, check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Save an Ambient timeout and wake the screen.** Run `cargo xtask verify --feature settings`. Inspect the `game`, `apps`, `settings`, `displays`, and `ambient-controls` pairs under `target/verify-evidence/settings/`. The last three share the Settings title. The final PNG precedes the timeout edit. Require the `settings ok` message, which follows the 15-second save check, idle timeout, and wake without opening Apps.
- **Open each group and edit device controls.** Run `python3 scripts/capture-redesign.py`. Under `target/redesign-evidence/`, compare `fan-curve.png` with `fan-reverted.png` after discard and `fan-edited.png` with `fan-saved.png` after reopening, then inspect `stick-lighting-edited.png` and both `brightness-edited*.png` frames. Check `control-fixture.log` for exactly one `save_fan_curves`, both `set_bottom_screen_brightness_sync` states, `set_rgb`, and at least two `set_bottom_screen_brightness` writes. The walkthrough leaves Displays through Ambient preview and wakes on Game.

## Gotchas

- The xtask fixture does not start Armada Control. It verifies navigation and the local Ambient setting, not device control writes.
- The redesign recorder uses a mock control socket. Its writes do not change a device or prove that a real device applies them.
