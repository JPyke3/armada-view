---
name: verify-armada-view
description: "Verify Armada View with Xvfb fixtures or live Steam on an ARM64 Wayland desktop. Use when changing host phases, Steam artwork, Ambient mode, Apps, app sessions, Performance, Settings, or verification commands."
---

# Verify armada-view

Armada View uses one iced window. The title and panel show the host phase when the bottom screen is not presenting. When it is presenting, the title identifies the artwork state on the Game screen, names the open controls screen, ends in `(ambient)`, or is `Armada View - Overview`. Open the [feature map](features/README.md) to choose a recipe.

Run every command from the repository root.

## Verify a PR without a handheld

Run `cargo xtask ci` for repeatable UI and state checks. It needs Xvfb, xdotool, ImageMagick, and a WGPU adapter. Save `target/verify-evidence/` with the PR results. Do not use the live Steam session for checks the fixtures already cover.

For Steam integration, use a dedicated ARM64 Wayland test machine with rootless Podman and GPU access. Follow the [local Steam setup](../../../README.md#test-locally-with-steam) in the PR checkout. Use a test Steam account, never a personal account on a machine that runs PR code. Review the code before running it on any machine with credentials. Do not report live Steam checks as automated CI results.

1. Record the PR commit and the running image digest with `git rev-parse HEAD` and `podman inspect --format '{{.ImageDigest}}' armada-view-dev`.
2. Open a game details page in Steam. Check that Armada View changes to that game's name or app ID. Open a second game and check that Armada View changes again. Leave the library details page and check for `No game` if nothing is running.
3. For changes to running-game detection, start an installed test game, leave its details page, and check that Armada View still shows it. Exit the game and check that Armada View returns to the current library selection or `No game`.
4. Save the observed titles or screenshots with the PR results. Do not capture Steam sign-in screens or account details. Close Armada View and stop the test container when finished.

The live session does not verify physical touch, power, hardware control, or Plasma app launch. Record those checks as not run unless a device covers them.

## Launch

Build and start an isolated instance:

```
cargo xtask launch --fixture waiting
```

Fixtures are `waiting`, `presenting`, `absent`, `dark`, `suspended`, `artwork-selected`, `artwork-missing`, and `ambient-mode`. `launch` writes a device profile in the same `printf %q` form as `/usr/libexec/armada/device-env`, and writes `armada-bottom-env` when the fixture has a bottom compositor. It starts Xvfb, starts `armada-view` on that display, and waits until the title contains the fixture's phase.

Every Xvfb launch sets `ARMADA_VIEW_STEAM_ROOT` to `steam` under the runtime directory. `artwork-selected`, `artwork-missing`, and `ambient-mode` also set `ARMADA_VIEW_SELECTION` to `selection` under that directory. The selection file is absent until a drive writes it, so those fixtures become ready on `Armada View - No game`. `presenting` uses that same title. `waiting` stays `Waiting for bottom screen`.

Ready means the title is already the fixture phase. A process that exists with the title `Armada View - Starting` is not ready.

The stamp is `target/verify-run/instance.json`. The runtime directory is `target/verify-run/runtime`. `launch` refuses when that stamp's pid is still alive.

`cargo xtask ci` and `cargo xtask verify` use Xvfb. For Ambient mode and Settings, use `verify --feature` to select WGPU. This needs a WGPU adapter, such as Mesa Lavapipe. A direct `launch --fixture` selects Tiny Skia.

On a device, with game mode up so `bottom-gamescope` has written `$XDG_RUNTIME_DIR/armada-bottom-env`:

```
cargo xtask launch --hardware
```

That runs `/usr/bin/armada-run-bottom -- target/debug/armada-view` when `armada-run-bottom` is on `PATH`. The script lives at `system_files/usr/bin/armada-run-bottom`. Its usage is `armada-run-bottom [--defaults] -- <command> [args...]`. `--defaults` sets a KDE session for Plasma, so this launch does not pass it. The script sources `armada-bottom-env` and execs the view. The view then opens on `WAYLAND_DISPLAY`, which that file sets to `gamescope-secondary`. `drive` refuses a hardware instance. Clean up your hardware instance before running `verify`, which launches an Xvfb fixture. CI never passes `--hardware`.

Tear the instance down with `cargo xtask cleanup`. Cleanup kills the stamped pids and deletes the runtime directory. It leaves `target/verify-evidence/`.

## Doctor

```
cargo xtask doctor
```

On Xvfb, doctor checks that the stamped pid is alive and its command line contains `armada-view`. It checks the runtime directory and `DISPLAY` against the stamp, requires `WAYLAND_DISPLAY` to be unset, and waits for a visible Armada View window. For a hardware launch, it checks the process and `WAYLAND_DISPLAY`, not the window. Run doctor before each manual drive.

## Drive

The harness is `cargo xtask`. It drives the real binary. It does not call `reduce` or set the host in process.

```
cargo xtask drive shell-phase
cargo xtask drive shell-power
cargo xtask drive artwork-selected
cargo xtask drive artwork-missing
cargo xtask drive ambient-mode
cargo xtask drive settings
```

`drive` selects the compiled recipe by feature ID and writes evidence under `target/verify-evidence/<feature>/`. A drive without a launch fails.

`cargo xtask verify --feature <id>` runs launch, doctor, drive, and cleanup for one feature. Start with no stamped instance. `cargo xtask verify --all` runs the six listed drives. `cargo xtask ci` runs formatting, Clippy with `-D warnings`, tests, `host-check`, and those same drives. Those tests cover app-session ordering, the session-bar touch targets, and the session protocol client. Apps, the full Performance and Settings walkthrough, and the Gamescope app-session smoke are not separate `verify --all` entries.

## Evidence

Each xtask capture writes `<name>.title.txt`, `<name>.png`, and an `actions.log` line with the title and the PNG path. The png is the window, not the whole X server. Proof is the title file and the png together. The title file is the action result. A phase screen's png shows that phase label. Selected artwork shows the hero and the cached logo, or the game name when the logo is absent. Missing artwork shows the name and `Artwork unavailable`.

Mocks are the fixture files in the runtime directory. They stand in for Armada's device profile, the bottom-gamescope environment file, and the proposed power feed. The feed file is not written by Armada today. The shell keeps the last good snapshot when a read fails, so a proof that only checks the title after a partial write is invalid. The harness replaces files by rename.

The xtask fixtures use Xvfb and `WINIT_UNIX_BACKEND=x11`. They do not exercise the device launch. On a device, `armada-run-bottom` sources `armada-bottom-env`, which sets `WAYLAND_DISPLAY` to `gamescope-secondary`. The bottom touchscreen arrives as a gamescope passthrough touch, and `/usr/libexec/armada/device-env` prints the profile. Those steps stay unverified until a run on the device covers them.

## Cleanup

```
cargo xtask cleanup
```

Cleanup kills the pid and the Xvfb pid recorded in the stamp. It does not kill by process name. It deletes `target/verify-run/` and keeps `target/verify-evidence/`. After cleanup, the evidence paths above must still exist. Confirm that before calling the run done.

## Helpers

`cargo xtask` is the helper. The alias is in `.cargo/config.toml`. The implementation is `xtask/src/main.rs`. Do not reimplement the screenshot beside it.

`cargo xtask proof` records the no-game, selected-hero, and missing-art frames, plus `selection-change.mp4`, under `/opt/cursor/artifacts`. CI does not run it.

For the Apps, Performance, and expanded Settings recipes, use the redesign recorder. Run `cargo build -p armada-view`, then run `python3 scripts/capture-redesign.py`. In addition to Xvfb and xdotool, the recorder needs ImageMagick, FFmpeg, a WGPU adapter, and an Outer Wilds `library_hero.jpg` under `appcache/librarycache/753640/` in the Steam root. Pass `--steam-root <path>` to override `~/.local/share/Steam`. Pass `--encoder libx264` if FFmpeg lacks OpenH264. For the Apps part of the recording, the host must have supported desktop entries, including a visible Graphics app such as Gwenview or Okular. The recorder copies a fixed list of entries from the host; it does not seed the catalog.

The recorder starts its own fixture and Xvfb. It checks the visible game title before the first input and does not use the xtask stamp. Run it once for the three recipes. It stops its processes on exit. Check that its screenshots, video, and logs remain in `target/redesign-evidence/`. The recorder does not produce `.title.txt` files. Use the walkthrough and named frames for visual proof, and the control fixture log for Settings writes.

```
cargo xtask help
```
