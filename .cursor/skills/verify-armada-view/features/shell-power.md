# Suspend and resume

View follows the lower display through suspend and wake. An open app or controls page returns after wake.

## Sub-features

- `power-suspend` shows `Suspended` while the compositor link is still up.
- `power-resume` restores the active panel or app.

## How to get to it (user POV)

- In Game Mode, open a lower-screen app and put the device to sleep. Wake and unlock it. Check that the same app accepts touch and that Home and Overview work. Repeat with a Settings page open.
- The isolated recipe starts with no game selected and supplies both power states.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `presenting` and title `Armada View - No game`.
- The runtime directory has `armada-bottom-env` and no power feed before the drive.

- **Show the presenting panel.** Launch the presenting fixture. Run `cargo xtask launch --fixture presenting` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Suspend.** Let the drive write the feed. Run `cargo xtask drive shell-power`. The title becomes `Armada View - Suspended`, then returns to `Armada View - No game`.
- **Proof.** Read `target/verify-evidence/shell-power/awake.title.txt`, `suspended.title.txt`, `resumed.title.txt`, and the three png files with the same stems. Awake and resumed title files read `Armada View - No game`, and their pngs show `No game selected`. Suspended shows `Suspended` in the title and on the panel.

## Gotchas

- The fixture writes `armada-view-feed`. The native service uses `ARMADA_VIEW_POWER_DIR=/run/armada` and the lower panel's DRM and backlight state. Check `suspend.active` or `fake-suspend.active` during sleep and `last-suspend` after wake. A frozen session may see only the last marker.
- `Suspended` wins over `Bottom screen off`. A feed that sets both `system=suspended` and `output=off` still titles the window `Suspended`.
- In this fixture, resume must return to `Armada View - No game`. A title that still contains `Suspended` after the drive is a failure.
