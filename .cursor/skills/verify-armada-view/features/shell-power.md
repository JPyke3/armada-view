# Power feed

Power feed shows session suspend and resume on the panel. Suspended replaces `On bottom screen`. Awake brings that phase back.

## Sub-features

- `power-suspend` shows `Suspended` while the compositor link is still up.
- `power-resume` shows `On bottom screen` again after the feed says awake.

## How to get to it (user POV)

- Look at the panel while it reads `On bottom screen`.
- Suspend the machine, then resume it.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `presenting` and title `Armada View - On bottom screen`.
- The runtime directory has `armada-bottom-env` and no power feed before the drive.

- **Show the presenting panel.** Launch the presenting fixture. Run `cargo xtask launch --fixture presenting` and `cargo xtask doctor`. The title is `Armada View - On bottom screen`.
- **Suspend.** Let the drive write the feed. Run `cargo xtask drive shell-power`. The title becomes `Armada View - Suspended`, then returns to `Armada View - On bottom screen`.
- **Proof.** Read `target/verify-evidence/shell-power/awake.title.txt`, `suspended.title.txt`, `resumed.title.txt`, and the three png files with the same stems. Awake and resumed show `On bottom screen`. Suspended shows `Suspended` and still names `DSI-1 on gamescope-secondary`.

## Gotchas

- Armada does not write `armada-view-feed` today. This journey proves the shell's reaction to that proposed file. It does not prove that suspend on a device updates the panel.
- `Suspended` wins over `Bottom screen off`. A feed that sets both `system=suspended` and `output=off` still titles the window `Suspended`.
- Resume must return to `On bottom screen`. A title that still contains `Suspended` after the drive is a failure.
