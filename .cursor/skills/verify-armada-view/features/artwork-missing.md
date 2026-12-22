# Missing game artwork

When the hero is missing, the Game screen shows the game name or Steam app ID above `Artwork unavailable`. The text sits in the center unless a cached logo occupies that space. With a logo, the text moves to the bottom.

## Sub-features

- `artwork-missing-copy` uses the app ID when the name is unknown.
- `artwork-missing-title` sets the window title to `Armada View - <appid> no art`.

## How to get to it (user POV)

- Open the Game screen while a game is running or selected in Steam and its library cache has no hero.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `artwork-missing` and title `Armada View - No game`.
- The steam root for this launch has no hero for app 730.

- **Open the presenting panel with no game.** Launch the artwork-missing fixture. Run `cargo xtask launch --fixture artwork-missing` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Select Counter-Strike 2.** Run `.cursor/skills/verify-armada-view/scripts/drive-artwork-missing.sh`. It runs doctor before each `cargo xtask drive artwork-missing` and checks for a centered caption. The title becomes `Armada View - 730 no art`. Run `cargo xtask cleanup` when the drive finishes.
- **Proof.** Read `target/verify-evidence/artwork-missing/missing.title.txt` and `missing.png`. The title file is `Armada View - 730 no art`. The png shows `Counter-Strike 2` and `Artwork unavailable`.

## Gotchas

- The title can change before the panel repaints. Reject a PNG that still shows `No game selected`, even if xtask reports success. The helper keeps earlier attempts in `stale-*/` under the feature evidence directory.
- A hero file for app 730 turns this screen into the selected-artwork screen. The fixture steam root starts empty.
- The title is `Armada View - 730 no art`. A title that is only `Armada View - 730` means a hero file was found.
- The fixture supplies neither a hero nor a logo. It does not check the missing-hero layout with a cached logo.
