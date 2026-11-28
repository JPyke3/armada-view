# armada-view

Second-screen shell for Armada game mode. The host model lives in `crates/core`. The iced window lives in `crates/shell`.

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

## Ambient mode

Open **Menu**, choose **Settings**, and select an **Inactivity timeout** under **Ambient mode**. The default is 1 minute. The new timeout takes effect immediately and stays set after a restart.

When the timeout expires, the panel turns black and shows the selected game's Steam logo in very dark grayscale. If the game has no cached logo, the panel is entirely black. Touch the panel, move the pointer, or press a key in the window to wake it.

If no timeout is saved, you can set `ARMADA_VIEW_AMBIENT_SECONDS` to a positive whole number of seconds before launch.

Run `cargo xtask verify --feature settings` to change the timeout in the fixture window and confirm that ambient mode starts. The screenshot is at `target/verify-evidence/settings/settings.png`.

Run `cargo xtask verify --feature ambient-mode` to capture both states with a test logo. The comparison is at `target/verify-evidence/ambient-mode/active-and-ambient.png`.
