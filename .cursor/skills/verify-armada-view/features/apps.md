# Apps

Apps lists desktop applications. Choose a category to narrow the catalog. Select an app to open it on the bottom screen or see why it could not open.

## Sub-features

- `apps-catalog` shows the available apps and their icons.
- `apps-categories` shows category counts and filters the catalog.
- `apps-launch` reports launch progress and failure.

## How to get to it (user POV)

- From the Game screen, tap **Open controls** in the bottom-right corner. Apps opens by default. From another controls tab, tap **Apps** in the footer. Inside a Settings group or editor, use **Back** until the tab icons return.
- Open the category picker, choose a category, then tap an app tile.

## Driving it with the redesign recorder

Preconditions:

- Build and check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Open, filter, and select an app.** Run `python3 scripts/capture-redesign.py`. In `target/redesign-evidence/`, inspect `apps.png`, `categories.png`, `apps-filtered.png`, and `launch-failed.png`. Check that the category changes from **All categories** to **Graphics**, with a reduced catalog, and that `launch-failed.png` says `COULD NOT OPEN ON BOTTOM SCREEN`. The script can write these files even if a click missed, so use the frames and video to confirm what happened.

## Gotchas

- Xvfb has no bottom Gamescope session. The recorder exercises launch failure only. A successful launch is an [app session](./app-sessions.md).
