# Power feed

Power feed shows session suspend and resume on the panel. `Suspended` replaces the normal view. Returning to awake restores it if the panel is on and the bottom link is still ready. In this fixture, the normal view is `No game selected`.

## Sub-features

- `power-suspend` shows `Suspended` while the compositor link is still up.
- `power-resume` shows `No game selected` again after the feed says awake.

## How to get to it (user POV)

- With a session feed available, suspend and resume while the bottom screen is presenting.
- For this recipe, start with no game selected. Armada does not publish the feed, so the recipe supplies both states.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `presenting` and title `Armada View - No game`.
- The runtime directory has `armada-bottom-env` and no power feed before the drive.

- **Show the presenting panel.** Launch the presenting fixture. Run `cargo xtask launch --fixture presenting` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Suspend.** Let the drive write the feed. Run `cargo xtask drive shell-power`. The title becomes `Armada View - Suspended`, then returns to `Armada View - No game`.
- **Proof.** Read `target/verify-evidence/shell-power/awake.title.txt`, `suspended.title.txt`, `resumed.title.txt`, and the three png files with the same stems. Awake and resumed title files read `Armada View - No game`, and their pngs show `No game selected`. Suspended shows `Suspended` in the title and on the panel.

## Gotchas

- Armada does not write `armada-view-feed` today. This journey proves the shell's reaction to that proposed file. It does not prove that suspend on a device updates the panel.
- `Suspended` wins over `Bottom screen off`. A feed that sets both `system=suspended` and `output=off` still titles the window `Suspended`.
- Resume must return to `Armada View - No game`. A title that still contains `Suspended` after the drive is a failure.
