# armada-view

Second-screen shell for Armada game mode. The host model lives in `crates/core`. The iced window lives in `crates/shell`.

See the [proposed bottom-screen design](design/README.md) for the editable Figcraft prototype and screen previews.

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

Open **Menu → Performance** on the bottom display. The frame time chart shows the last 12 seconds of samples and marks 16.7 ms, the frame time at 60 FPS. The cards below show GPU load, CPU load, and RAM used. The display stays active on Performance until you switch screens or game mode turns off the panel.

Armada reads live [MangoHUD CSV logs](https://github.com/flightlessmango/MangoHud#fps-logging). It does not consume Steam's Gamescope-to-MangoApp frame feed. Without a fresh log, Armada shows the Linux system metrics it can read and leaves FPS and frame time blank. Hardware support varies by driver and sandbox permissions.

1. Create the log directory with `mkdir -p "$HOME/.local/share/armada-view/mangohud"`.
2. For a game that uses MangoHUD, add these options to its MangoHUD configuration. Expand `~` to your home directory if your MangoHUD version does not expand it.

   ```ini
   output_folder=~/.local/share/armada-view/mangohud
   log_interval=200
   ram
   ```

3. Start the game and press MangoHUD's logging shortcut, `Left Shift+F2`. To start logging automatically, add `autostart_log=1` to the MangoHUD configuration.

Armada uses the newest active log in the directory. Use the directory for one game session at a time. Set `ARMADA_VIEW_MANGOHUD_LOG_DIR` before launching Armada to use another directory. Grant Flatpak read access if you use a directory outside the default location.

Run `cargo xtask performance-preview` with Xvfb, xdotool, ImageMagick, and a Vulkan adapter such as Mesa Lavapipe to render the overlay with synthetic MangoHUD readings. The screenshot is at `target/verify-evidence/performance-overlay/performance.png`.

## Ambient mode

Open **Menu**, choose **Settings**, and select an **Inactivity timeout** under **Ambient mode**. The default is 1 minute. The new timeout takes effect immediately and stays set after a restart.

When the timeout expires on Game, Apps, or Settings, the panel turns black and shows the selected game's Steam logo in very dark grayscale. If the game has no cached logo, the panel is entirely black. Touch the panel, move the pointer, or press a key in the window to wake it.

If no timeout is saved, you can set `ARMADA_VIEW_AMBIENT_SECONDS` to a positive whole number of seconds before launch.

Run `cargo xtask verify --feature settings` to change the timeout in the fixture window and confirm that ambient mode starts. The screenshot is at `target/verify-evidence/settings/settings.png`.

Run `cargo xtask verify --feature ambient-mode` to capture both states with a test logo. The comparison is at `target/verify-evidence/ambient-mode/active-and-ambient.png`.
