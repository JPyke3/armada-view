# Armada View

Armada View puts the highlighted Steam game, apps, performance readings, and device settings on a handheld's lower screen. The upper screen stays with Steam or the running game.

## Start in Game Mode

The [R1 image](https://github.com/JPyke3/armada/tree/armada-view-r1) includes the native app, Gamescope, MangoApp, and Armada Control. On a new dual-screen installation, View starts when the bottom display is ready. Upgrades keep the account's existing **Bottom Screen** preference. To enable View, open **Armada Control > Settings > Dual Screen Features > Bottom Screen** on the main display.

Highlight a game in Steam's library. Its artwork follows the selection before you open the details page. A running game takes priority. View looks for the active account's custom hero and logo, then the Steam library cache. Missing artwork falls back to the game's name or ID. Tap the lower-right controls button to open **Apps**, **Performance**, or **Settings**.

View follows both native and simulated sleep. On wake, the current app or panel returns. If the bottom compositor exits, Game Mode restarts it and View. Apps connected to the old compositor may need to be reopened.

Check **Settings > System > Diagnostics** or run `armada-view --version` to identify the installed build.

## Development

The host model lives in `crates/core`, the native window in `crates/shell`, and the Armada Control client in `crates/control`.

See the [bottom-screen design](design/README.md) for the editable Figcraft prototype and the [native screenshots and walkthrough](docs/screenshots/redesign/README.md) for the implementation.

```
cargo xtask ci
```

That command formats, runs clippy, runs the tests, exhausts the host state machine, and drives the window against a mock game-mode fixture.

## Test locally with Steam

Use an ARM64 Linux host with a Wayland desktop, a GPU render node, rootless Podman with crun, and the Rust build dependencies for Armada View.

From this checkout, launch Steam Big Picture in a nested Gamescope window:

```sh
./scripts/dev-session.sh steam
```

The launcher pulls `ghcr.io/armada-os/armada:testing`, the published build of Armada's `main` branch. To use an image you built or pulled yourself, pass its local name after `steam`. Set `ARMADA_DEV_RENDER_NODE` if the launcher picks the wrong GPU.

Steam uses the host's internet connection through Podman. The launcher omits the Steam Deck setup flags so you can sign in without scanning for Wi-Fi in the container. Steam saves its login, downloads, and artwork under `${XDG_DATA_HOME:-$HOME/.local/share}/armada-view/steam-home`. It does not mount your normal Steam profile.

When Steam opens, launch Armada View from a second terminal in the same checkout:

```sh
./scripts/dev-session.sh view
```

Left-click and drag in the half-scale Thor window to simulate one finger. Open a game's details or start a game to exercise artwork lookup. The helper copies the library route without exposing the Steam debugger to the host. Highlight tracking requires the R1 Decky plugin. Run `cargo xtask verify --feature steam-focus` to check rapid changes, custom artwork, running game priority, and fallback without Steam.

Close Armada View independently. To stop Steam, run `podman stop armada-view-dev`. Steam data stays on disk. If you restart Steam, also restart Armada View so it reads process IDs from the new container.

This mode does not boot the Armada OS. The Apps tab cannot launch Plasma apps because there is no trusted bottom Gamescope session. Armada Control hardware settings, suspend, panel power, and multitouch are not available.

## Standalone packages

The native Game Mode service needs no separate download. To test an alternate build, use the ARM64 AppImage or Flatpak from [GitHub Releases](https://github.com/JPyke3/armada-view/releases) or a branch's CI artifacts. Check the version before testing.

In Game Mode, stop the existing lower shell with `systemctl --user stop armada-bottom-screen.service` before launching a standalone build. Run `systemctl --user start armada-bottom-screen.service` to return to the installed shell.

### AppImage

```sh
chmod +x armada-view-aarch64.AppImage
armada-run-bottom -- ./armada-view-aarch64.AppImage
```

If FUSE is unavailable, launch with `APPIMAGE_EXTRACT_AND_RUN=1 armada-run-bottom -- ./armada-view-aarch64.AppImage`.

### Flatpak

Install the bundle for your user account. It uses the Freedesktop 25.08 runtime from Flathub.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user --bundle ./armada-view-aarch64.flatpak
```

On R1, Flatpak reads the highlighted tile and sleep state from `/run/armada/view`. It uses Steam’s `RunningAppID` to identify the running game because host process IDs are private to the host.

Read the device profile on the host and pass it to Flatpak when you launch the app.

```sh
profile=$(/usr/libexec/armada/device-env) &&
  armada-run-bottom -- flatpak run --user \
    --env="ARMADA_VIEW_DEVICE_PROFILE=$profile" io.github.JPyke3.ArmadaView
```

GitHub Actions builds both packages on pushes and pull requests. Publishing a GitHub Release builds the tagged revision and attaches both packages after the checks pass.

## Performance overlay

Open **Controls > Performance**. Tap a number to change the layout while you play. View remembers the selection until it quits. Ambient mode stays off on every Performance screen, including **OFF**.

| Level | Readings |
| --- | --- |
| OFF | Hides the readings. Tap the blank area or tap **OFF** again to return to the game screen. |
| 1 | Large FPS counter |
| 2 | FPS, frame time, CPU and GPU usage, battery level, discharge power and remaining time |
| 3 | FPS, frame time with minimum and maximum, CPU and GPU usage, temperatures and clocks, battery, RAM and VRAM |
| 4 | Per-core usage and clocks on the first page. Battery, memory, refresh rate, upscaler and network traffic on the second. |

Swipe sideways on **4**, tap either dot or tap **4** again to switch pages. Swipe down over the readings to return to the controls. Press Escape to close Performance.

The [R1 MangoApp exporter](integration/mangohud/README.md) supplies up to 12 seconds of frame times even with Steam's overlay hidden. The graph resets on wake or game change. Stale readings clear after three seconds. A dash means the reading is unavailable.

The overlay uses a subset of Nunito Sans under the [SIL Open Font License](crates/shell/assets/nunito-sans/OFL.txt). Run `armada-view --font-license` to read it.

### Fallback for older images

On an image without the exporter, [MangoHUD CSV logs](https://github.com/flightlessmango/MangoHud#fps-logging) can supply periodic readings. Keep separate directories for each game.

1. Create `~/.local/share/armada-view/mangohud/<appid>`. Replace `<appid>` with the game's Steam app ID.
2. Add these options to the game's MangoHUD configuration. Replace the example app ID with yours. Expand `~` if your MangoHUD version does not expand it.

   ```ini
   output_folder=~/.local/share/armada-view/mangohud/753640
   log_interval=200
   ram
   ```

3. Start the game and press `Left Shift+F2` to start logging. Add `autostart_log=1` to log at startup.

Use `ARMADA_VIEW_MANGOHUD_LOG_DIR` to set a different parent directory. Grant Flatpak read access if it is outside the default location.

Run `cargo xtask performance-preview` with Xvfb, xdotool, ImageMagick, and a Vulkan adapter such as Mesa Lavapipe to render the overlay with synthetic MangoHUD readings. The screenshot is at `target/verify-evidence/performance-overlay/performance.png`.

## Apps and device controls

Open **Controls > Apps** for compatible entries from the Plasma menu. The picker skips launchers that switch sessions or hand off to an existing window. App sessions require native Armada View and [bottom Gamescope app-session support](integration/gamescope/README.md). The Armada View Flatpak cannot launch host applications.

Gamescope reserves a strip for Home and Overview. Apps use the rest of the bottom panel, so the controls cannot cover app content. Armada View does not launch apps on the main display or fall back to an unmanaged window. Only direct Wayland launches are supported.

Tap the circle in an app to return to game artwork. Tap a running app's icon in the right-edge dock to resume it. Tap the square in an app to open **Overview**, where the arrows browse running apps and a tap on a preview resumes the selected app. **Close all** and the card's × send normal window close requests. If an app asks to save or confirm, respond in that app. Its dock entry stays until the window closes.

**Settings** has six groups. In an unlocked Game Mode session the [Armada Control companion](integration/armada-control/README.md) lets you edit power profiles, fan curves, lighting, controller emulation, display brightness, and supported system settings. Editing a power profile leaves the active one selected. Local ambient settings and bottom display information work without the companion.

In **Cooling**, drag a fan point or tap **Exact values** to adjust its temperature and fan speed one step at a time. Tap **Review** to compare the draft with the saved curve. Choose **Save changes** to apply it or **Revert draft** to undo your edits.

Use Armada Control on the main screen to edit game compatibility and launch policy or calibrate controllers and panel refresh. View shows saved game profiles and supported panel calibration readings. Steam manages downloads during sleep.

## Ambient mode

Open **Settings**, **Displays**, then **Ambient mode**. Choose the timeout or select **Preview ambient wake**. The default timeout is one minute. Armada View saves the new timeout immediately.

Inactivity on the game view dims the Steam logo on black. If the game has no cached logo, the screen is black. Tap or press a key to wake the screen. A wake tap does not activate Controls.

If no timeout is saved, set `ARMADA_VIEW_AMBIENT_SECONDS` to a positive whole number of seconds before launch.

Run `cargo xtask verify --feature settings` to change the timeout in the fixture window and confirm that ambient mode starts. The screenshot is at `target/verify-evidence/settings/settings.png`.

Run `cargo xtask verify --feature ambient-mode` to capture both states with a test logo. The comparison is at `target/verify-evidence/ambient-mode/active-and-ambient.png`.
