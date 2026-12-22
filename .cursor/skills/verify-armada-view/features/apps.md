# Apps

Apps lists desktop applications. Choose a category to narrow the catalog. Select an app to open it on the bottom screen or see why it could not open.

## Sub-features

- `apps-catalog` shows the available apps and their icons.
- `apps-categories` shows category counts and filters the catalog.
- `apps-launch` reports launch progress and failure.

## How to get to it (user POV)

- From the Game screen, tap **Open controls** in the bottom-right corner. Apps opens by default. From Performance or the Settings overview, tap **Apps** in the footer. On a nested Settings page, use **Back** to reach the overview first.
- Check that Steam and Return to Game Mode are absent. Open the category picker, choose a category, then tap an app tile. If opening fails, choose **Try again** or **Back to Apps**.

## Driving it with the redesign recorder

Preconditions:

- Build and check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Open and filter.** Run `python3 scripts/capture-redesign.py`. In `target/redesign-evidence/`, compare `apps.png` with `apps-filtered.png`. Check that the grid narrows and the new count matches the chosen category in `categories.png`.
- **Select an app.** In the same recording, check that the selected tile leads to `COULD NOT OPEN ON BOTTOM SCREEN` in `launch-failed.png`. Confirm the app name and both recovery buttons.

## Gotchas

- Xvfb has no bottom Gamescope session. The recorder exercises launch failure only. A successful launch is an [app session](./app-sessions.md).
