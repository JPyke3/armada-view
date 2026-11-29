# armada-view

Second-screen shell for Armada game mode. The host model lives in `crates/core`, the native window in `crates/shell`, and the Armada Control client in `crates/control`.

See the [bottom-screen design](design/README.md) for the editable Figcraft prototype and the [native screenshots and walkthrough](docs/screenshots/redesign/README.md) for the implementation.

```
cargo xtask ci
```

That command formats, runs clippy, runs the tests, exhausts the host state machine, and drives the window against a mock game-mode fixture.

## Install on Armada

Download the ARM64 AppImage or Flatpak from [GitHub Releases](https://github.com/JPyke3/armada-view/releases).

Run the launch command from a shell while Armada game mode is running. It selects the bottom display.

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

Read the device profile on the host and pass it to Flatpak when you launch the app.

```sh
profile=$(/usr/libexec/armada/device-env) &&
  armada-run-bottom -- flatpak run --user \
    --env="ARMADA_VIEW_DEVICE_PROFILE=$profile" io.github.JPyke3.ArmadaView
```

GitHub Actions builds both packages on pushes and pull requests. Publishing a GitHub Release builds the tagged revision and attaches both packages after the checks pass.

## Performance overlay

Open the corner **Controls** button and choose **Performance**. Frame pacing shows the last 12 seconds of fresh frame-time samples. Switch to **CPU & GPU**, **Memory**, or **Battery** for device readings. A reading that the device does not report stays blank. Periodic samples cannot provide per-frame percentiles, so the MangoHUD feed does not fill in P99 or 1% low.

Armada View can read real app-frame intervals from the [optional MangoApp exporter](integration/mangohud/README.md). Stock MangoApp does not export those intervals to a second client. You can also use [MangoHUD CSV logs](https://github.com/flightlessmango/MangoHud#fps-logging). Put each game's logs in its own app ID directory so Armada View does not reuse data from another game.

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

Open **Controls**, then **Apps**, to browse the Plasma app catalog. App sessions require native Armada View, such as the AppImage, and `sway` installed on the host. Install `grim` to see app previews in Overview. The Armada View Flatpak cannot launch host applications.

Armada View verifies the bottom Gamescope connection before starting a private Sway compositor. It requests the bottom output's current pixel dimensions at scale 1 and checks the nested mode before enabling app launches. It does not change the panel mode. App windows use the full nested output, while floating dialogs keep their own size. Armada View does not launch apps on the main display or fall back to an unmanaged window. Only direct Wayland launches are supported.

Use Armada View instead of a separate Plasma Mobile session on the bottom display. Armada View does not stop that session for you. Returning Home keeps apps running, but quitting Armada View ends its private compositor and disconnects its apps.

Tap the circle in an app to return to game artwork. Tap a running app's icon in the right-edge dock to resume it. Tap the square in an app to open **Overview**, where the arrows browse running apps and a tap on a preview resumes the selected app. **Close all** and the card's × send normal window close requests. If an app asks to save or confirm, respond in that app. Its dock entry stays until the window closes.

On a development host with Sway, Grim, Konsole, Dolphin, and a systemd user manager, run `cargo build -p armada-view` and `python3 scripts/verify-app-sessions.py` to drive this flow on a private Wayland display. Find the screenshots under `target/verify-evidence/app-sessions-*`. The verifier refuses to run on a host with an Armada bottom Gamescope service.

**Settings** has six groups. With the [optional Armada Control companion bridge](integration/armada-control/README.md), you can edit power profiles, fan curves, lighting, controller emulation, display brightness, and supported system settings. Local ambient settings and bottom display information do not need the bridge.

Use Armada Control on the main screen to edit game compatibility and launch policy, calibrate controllers or panel refresh, and set Steam's sleep-download policy. Armada View shows game profiles and supported panel calibration readings without editing them.

## Ambient mode

Open **Settings**, **Displays**, then **Ambient mode**. Choose the timeout or select **Preview ambient wake**. The default timeout is one minute. Armada View saves the new timeout immediately.

Inactivity on the game view dims the Steam logo on black. If the game has no cached logo, the screen is black. Tap or press a key to wake the screen. A wake tap does not activate Controls.

If no timeout is saved, set `ARMADA_VIEW_AMBIENT_SECONDS` to a positive whole number of seconds before launch.

Run `cargo xtask verify --feature settings` to change the timeout in the fixture window and confirm that ambient mode starts. The screenshot is at `target/verify-evidence/settings/settings.png`.

Run `cargo xtask verify --feature ambient-mode` to capture both states with a test logo. The comparison is at `target/verify-evidence/ambient-mode/active-and-ambient.png`.
