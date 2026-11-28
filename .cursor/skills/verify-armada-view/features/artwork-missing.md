# Missing game artwork

The presenting panel names the selected game and says the artwork is unavailable. The window title ends in `no art`.

## Sub-features

- `artwork-missing-copy` shows the game name and `Artwork unavailable` on the dark field.
- `artwork-missing-title` sets the window title to `Armada View - 730 no art`.

## How to get to it (user POV)

- Open the second screen while a game is selected in Steam game mode.
- App 730 is named Counter-Strike 2 and its library cache has no hero.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `artwork-missing` and title `Armada View - No game`.
- The steam root for this launch has no hero for app 730.

- **Open the presenting panel with no game.** Launch the artwork-missing fixture. Run `cargo xtask launch --fixture artwork-missing` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Select Counter-Strike 2.** Let the drive write the selection file and leave the hero absent. Run `cargo xtask drive artwork-missing`. The title becomes `Armada View - 730 no art`.
- **Proof.** Read `target/verify-evidence/artwork-missing/missing.title.txt` and `missing.png`. The title file is `Armada View - 730 no art`. The png shows `Counter-Strike 2` and `Artwork unavailable`.

## Gotchas

- A hero file for app 730 turns this screen into the selected-artwork screen. The fixture steam root starts empty.
- The title is `Armada View - 730 no art`. A title that is only `Armada View - 730` means a hero file was found.
- The panel polls every 200 ms. The drive writes the selection after launch and waits for the title.
