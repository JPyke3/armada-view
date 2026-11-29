# Missing game artwork

When the Game screen cannot find the hero, it names the game and shows `Artwork unavailable`. A cached logo can still appear. The window title ends in `no art`.

## Sub-features

- `artwork-missing-copy` shows the game name and `Artwork unavailable` on the dark field.
- `artwork-missing-title` sets the window title to `Armada View - 730 no art`.

## How to get to it (user POV)

- Open the Game screen while a game is running or selected in Steam and its library cache has no hero.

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
- The fixture supplies neither a hero nor a logo. It does not check the missing-hero layout with a cached logo.
