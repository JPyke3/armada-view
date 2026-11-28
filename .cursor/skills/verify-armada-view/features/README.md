# armada-view verification map

This directory is the maintained source for verifying the user-facing behavior of armada-view. Read the index before driving the app, then use the matching feature file as the recipe.

## Baseline preconditions

- Run from the repository root.
- Use `cargo xtask launch` so the instance has its own runtime directory and X display.
- Require `bash`, `Xvfb`, `xdotool`, `import`, `convert`, and `libxkbcommon-x11`.
- Run `cargo xtask doctor` and require a title that starts with `Armada View`.
- Never drive an instance that was not started by this verification run.

## Driving conventions

- Start every recipe from the launch fixture named in that recipe.
- Treat window titles as literal. Keep the phase text unchanged.
- Drive the window only through `cargo xtask drive <feature>`.
- Restore nothing by hand. `cargo xtask cleanup` removes the runtime directory.
- Do not remove proof artifacts during cleanup.

## Proof and skip reporting

- Capture the user action and the resulting title, not only the final screenshot.
- UI proof is the `.title.txt` file plus the `.png` of the same step.
- The png must show the screen the title file records. A phase screen shows its phase label. Selected artwork shows the hero and the logo, or the game name when the logo is absent. Missing artwork shows the name and `Artwork unavailable`.
- Record the feature id in the evidence directory name.
- Report an unreachable path with the attempted command and the unmet precondition.
- Do not report a skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior. It then uses exactly four H2 sections in this order.

1. `Sub-features` lists short IDs with one line for each behavior.
2. `How to get to it (user POV)` lists every user entry point.
3. `Driving it with cargo xtask` starts with `Preconditions:` and uses labeled bullets that pair each user action with an exact command and observable result.
4. `Gotchas` lists traps that can waste or invalidate a verification run.

Keep implementation details out of the map. Name only user paths, stable handles, required state, commands, and observable proof.

## Features

- [Shell phase](./shell-phase.md) covers the panel while the bottom compositor is down, then the no-game screen after it comes up.
- [Power feed](./shell-power.md) covers suspend and resume of the session feed.
- [Selected artwork](./artwork-selected.md) covers the hero, logo, and text fallback for the selected game.
- [Missing artwork](./artwork-missing.md) covers a selected game whose hero file is absent.
- [Ambient mode](./ambient-mode.md) covers the idle timeout, the dimmed logo, and wake on input.
