# Why the game stays underneath

The player spends most of the session looking at the game, not managing the device. Making Apps the first screen put an occasional task in the place reserved for game artwork. A fourth tab called Game would restore the artwork but leave utility navigation on it throughout play.

| Reference | Documented behavior | Armada decision |
| --- | --- | --- |
| [PS5 Control Center, Sony](https://www.playstation.com/en-us/ps5/ps5-features/) | Pressing the PS button during play opens an overlay for frequently used system features without leaving gameplay. | One visible sliders button opens a sheet. Its tabs belong to the sheet, not to the game view. Leave the artwork visible above it. |
| [Steam Deck software, Valve](https://www.steamdeck.com/en/software) | Players can check notifications without leaving a game and access Steam Chat at the push of a button. | Checking frame time should not switch the primary display. Put Performance alongside the other temporary tools, not permanently over the artwork. |
| [RetroArch Quick Menu, Libretro](https://docs.libretro.com/guides/quick-menu/) | The menu shows options for the current content, pauses it in the background, and provides **Resume Content**. | Borrow the explicit return, not the pause. The corner × returns straight to the same artwork even after several tab changes. Calling it Resume would falsely imply the game stopped. |

## What changes on a second screen

Unlike a console overlay on a television, this sheet has its own touchscreen. The player should not need to know a controller shortcut or discover a swipe. Keep the only entry in the lower right. Use the same touch target for opening and closing. Change its symbol, not its position. Launching a Plasma app intentionally hands the lower display to that app. Merely opening Controls does not.

Ambient is a display state, not a utility. The existing `menu` branch defines it in `crates/shell/src/idle.rs` and `crates/shell/src/logo.rs`: dim the current game's logo on black after inactivity. The first tap restores the game view. A second, deliberate tap opens Controls. If the game has no logo, leave the idle panel black rather than substituting the Armada mark.
