# Settings

Settings groups bottom-screen controls into Game profiles, Power profiles, Cooling, Input & lights, Displays, and System. Ambient mode can be configured locally. Device controls require Armada Control.

## Sub-features

- `settings-navigation` opens each group and returns to the overview.
- `settings-ambient` saves the idle timeout and previews Ambient mode.
- `settings-device-controls` edits fan curves, stick lighting, and bottom-screen brightness.

## How to get to it (user POV)

- Tap **Open controls**, then **Settings** in the footer. Tap a group to open it.
- Open **Displays**, then **Ambient mode**, to change the timeout or select **Preview ambient wake**.
- Open **Cooling** for the fan editor, **Input & lights** for stick lighting, or **Displays** for bottom-screen brightness.

## Driving it with cargo xtask

Preconditions:

- Start with no stamped instance and a WGPU adapter. For the expanded walkthrough, check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Save an Ambient timeout and wake the screen.** Run `cargo xtask verify --feature settings`. It opens Apps, Settings, Displays, and Ambient mode. It selects a 15-second timeout, checks that it was saved, and waits for Ambient mode on the Game screen. A click on the controls corner wakes the screen without opening Apps. Inspect the `game`, `apps`, `settings`, `displays`, and `ambient-controls` title and PNG pairs under `target/verify-evidence/settings/`.
- **Open each group and edit device controls.** Run `python3 scripts/capture-redesign.py`. Inspect the group, fan, lighting, and brightness frames under `target/redesign-evidence/`. Check `control-fixture.log` for fan, lighting, and brightness writes. The video also records the Ambient preview and wake. If the walkthrough stops early or captures blank frames, check `shell.log` before treating the corresponding steps as covered.

## Gotchas

- The xtask fixture does not start Armada Control. It checks navigation and the local Ambient setting, not device control writes. The title can change before the controls transition finishes; check that each PNG shows its named screen, even if the title matches. If the drive stays on Apps, report the timeout check as failed; opening Settings in the recorder does not prove that a timeout was saved.
- The redesign recorder uses a mock control socket. Its writes do not change a device or prove that a real device applies them.
