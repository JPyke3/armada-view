# armada-view verification map

This directory is the maintained source for verifying the user-facing behavior of armada-view. Read the index before driving the app, then use the matching feature file as the recipe.

## Baseline preconditions

- Run from the repository root.
- Use the launch command in the recipe. Each helper uses its own runtime directory and X display.
- Require `bash`, `Xvfb`, `xdotool`, `import`, `convert`, and `libxkbcommon-x11`. For xtask cleanup, check that `type -P kill` in Bash finds an executable.
- For a stamped xtask instance, run `cargo xtask doctor` and require a title that starts with `Armada View`. `cargo xtask verify --feature` runs doctor for you. The redesign recorder checks its own visible window title before driving.
- Never drive an instance that was not started by this verification run.

## Driving conventions

- Start every recipe from the launch fixture named in that recipe.
- Treat window titles as literal. Keep the phase text unchanged.
- Use the driver named in the recipe. Run the shared redesign walkthrough once for Apps, Performance, and expanded Settings.
- Restore nothing by hand. For manual xtask drives, `cargo xtask cleanup` removes the runtime directory. The redesign recorder cleans up its own processes and runtime.
- Do not remove proof artifacts during cleanup.

## Proof and skip reporting

- Keep evidence of the action and the resulting screen, not only the final screenshot.
- For xtask, pair the `.title.txt` file with the `.png` of the same step. For the redesign recorder, use the named PNG frames, walkthrough video, and control log when applicable.
- Check that the PNG matches the title. A phase screen shows its phase label. A hero appears with a logo or a text caption. Missing artwork shows a text caption and `Artwork unavailable`. The caption uses the Steam app ID if the name is unknown.
- Keep xtask evidence under the feature ID. For a shared redesign recording, record the frame names for each feature in the run notes.
- Report an unreachable path with the attempted command and the unmet precondition.
- Do not report a skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior. It then uses exactly four H2 sections in this order.

1. `Sub-features` lists short IDs with one line for each behavior.
2. `How to get to it (user POV)` lists every user entry point.
3. `Driving it with cargo xtask`, `Driving it with the redesign recorder`, or `Driving it with the app-session check` starts with `Preconditions:` and pairs each user action with a command and observable result.
4. `Gotchas` lists traps that can waste or invalidate a verification run.

Keep implementation details out of the map. Name only user paths, stable handles, required state, commands, and observable proof.

## Features

- [Shell phase](./shell-phase.md) covers the panel while the bottom compositor is down, then the no-game screen after it comes up.
- [Suspend and resume](./shell-power.md) covers sleep, wake, and the lower panel.
- [Selected artwork](./artwork-selected.md) covers highlighted games, account artwork, running game priority, and fallback.
- [Missing artwork](./artwork-missing.md) covers a selected game whose hero file is absent.
- [Ambient mode](./ambient-mode.md) covers the idle timeout, the dimmed logo, and wake on input.
- [Apps](./apps.md) covers the app catalog, category filters, and launch feedback.
- [App sessions](./app-sessions.md) covers a bottom-screen app, the running-app dock, and Overview.
- [Performance](./performance.md) covers frame pacing, CPU and GPU, memory, and battery.
- [Settings](./settings.md) covers settings navigation, Ambient controls, and device controls.
