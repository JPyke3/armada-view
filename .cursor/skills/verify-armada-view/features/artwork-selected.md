# Selected game artwork

The presenting panel shows the selected game's hero and cached logo. The game name appears when the logo is absent. The window title is the app id.

## Sub-features

- `artwork-hero` fills the panel with the library hero.
- `artwork-logo` shows the logo over the bottom scrim and uses the game name when the logo is absent.
- `artwork-title` sets the window title to `Armada View - 570`.

## How to get to it (user POV)

- Open the second screen while a game is selected in Steam game mode.
- App 570 is named Dota 2 and its library cache has a hero image.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `artwork-selected` and title `Armada View - No game`.
- `ARMADA_VIEW_SELECTION` points at `selection` in the runtime directory, and that file is absent.
- `ARMADA_VIEW_STEAM_ROOT` points at `steam` in the runtime directory, and that directory has no hero yet.

- **Open the presenting panel with no game.** Launch the artwork-selected fixture. Run `cargo xtask launch --fixture artwork-selected` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Select Dota 2.** Run `cargo xtask drive artwork-selected`. The drive writes the selection and the hero. The title becomes `Armada View - 570`. The drive then adds a fixture logo to the cache.
- **Proof.** Read the captures in `target/verify-evidence/artwork-selected/`. `selected-without-logo.png` shows the hero and `Dota 2`. `selected.png` shows the hero and the fixture logo. Both title files read `Armada View - 570`.

## Gotchas

- Launch `presenting` and this drive fails. That fixture does not set `ARMADA_VIEW_SELECTION`, so the shell never reads the selection file.
- The hero file is `steam/appcache/librarycache/570/library_hero.png`. The window loader picks the format from the file extension, so the fixture writes PNG bytes at the `.png` path.
- The panel polls every 200 ms. The drive writes the selection after launch and waits for the title. `Armada View - 570 no art` is not a pass.
