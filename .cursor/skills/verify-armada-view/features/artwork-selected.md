# Selected game artwork

The Game screen shows the hero and cached logo for the running game or the Steam library selection. Without a logo, it shows the game name or, if the name is unknown, the Steam app ID.

## Sub-features

- `artwork-hero` fills the panel with the library hero.
- `artwork-logo` shows the logo or text caption over the bottom scrim.
- `artwork-title` sets the window title to `Armada View - <appid>`.

## How to get to it (user POV)

- Move focus between library tiles without opening a details page. Open the Steam Store. The last highlighted game stays on the lower screen without a library caption.
- Start a game. The running game's artwork takes precedence and has the `NOW PLAYING` caption.

## Driving it with cargo xtask

Preconditions:

- `cargo xtask doctor` reports fixture `artwork-selected` and title `Armada View - No game`.
- `ARMADA_VIEW_SELECTION` points at `selection` in the runtime directory, and that file is absent.
- `ARMADA_VIEW_STEAM_ROOT` points at `steam` in the runtime directory, and that directory has no hero yet.

- **Open the presenting panel with no game.** Launch the artwork-selected fixture. Run `cargo xtask launch --fixture artwork-selected` and `cargo xtask doctor`. The title is `Armada View - No game`.
- **Select Dota 2.** Run `cargo xtask drive artwork-selected`. The drive writes the selection and the hero. The title becomes `Armada View - 570`. The drive then adds a fixture logo to the cache.
- **Proof.** In `target/verify-evidence/artwork-selected/`, check that `selected-without-logo.png` shows the hero and `Dota 2`. In `selected.png`, the fixture logo replaces the name. Both frames should say `NOW PLAYING`. The drive reuses `Armada View - 570` for both title files, so only the images show the change.

- **Follow the library highlight.** Run `cargo xtask verify --feature steam-focus` separately. Check the `steam-focus ok` result and the shortcut image in `target/verify-evidence/steam-focus/`. The drive changes tiles rapidly, switches accounts, starts and stops a game, checks that the last selection returns, then switches accounts and lets the highlight expire.

## Gotchas

- Launch `presenting` and this drive fails. That fixture does not set `ARMADA_VIEW_SELECTION`, so the shell never reads the selection file.
- The fixture writes `steam/appcache/librarycache/570/0123456789abcdef0123456789abcdef01234567/library_hero.png` and exercises the hashed cache layout.
- The artwork-selected fixture supplies a running game. To test Steam itself, repeat the tile check in Game Mode. `Armada View - 570 no art` is not a pass.
