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

Every Xvfb launch sets `ARMADA_VIEW_STEAM_ROOT` to `steam` under the runtime directory. `artwork-selected`, `artwork-missing`, and `ambient-mode` also set `ARMADA_VIEW_SELECTION` to `selection` under that directory. The selection file is absent until a drive writes it, so those fixtures become ready on `Armada View - No game`.

`presenting` expects the same no-game title. `waiting` expects it after attachment. Both can still detect a Steam library details page on the host. Set `ARMADA_VIEW_STEAM_TARGETS=/dev/null` on the fixture launch or verification command to isolate these checks from Steam browsing.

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

Each xtask capture writes `<name>.title.txt`, a window screenshot `<name>.png`, and an `actions.log` line with the title and PNG path. The driver can reuse a title across captures. Inspect each PNG for the visible result, especially when the logo changes or you move between Settings pages. See the [proof checks](features/README.md#proof-and-skip-reporting).

Mocks are the fixture files in the runtime directory. They stand in for Armada's device profile, the bottom-gamescope environment file, and the proposed power feed. The feed file is not written by Armada today. The shell keeps the last good snapshot when a read fails, so a proof that only checks the title after a partial write is invalid. The harness replaces files by rename.

The xtask fixtures use Xvfb and `WINIT_UNIX_BACKEND=x11`. They do not exercise the device launch. On a device, `armada-run-bottom` sources `armada-bottom-env`, which sets `WAYLAND_DISPLAY` to `gamescope-secondary`. The bottom touchscreen arrives as a gamescope passthrough touch, and `/usr/libexec/armada/device-env` prints the profile. Those steps stay unverified until a run on the device covers them.

## Cleanup

```
cargo xtask cleanup
```

Cleanup sends signals to the stamped app and Xvfb PIDs using the external `kill` command. It removes the stamped runtime directory and `target/verify-run/instance.json`. The empty `target/verify-run/` directory can remain. Confirm that both processes have exited and the files under `target/verify-evidence/` still exist.

## Helpers

`cargo xtask` is the helper. The alias is in `.cargo/config.toml`. The implementation is `xtask/src/main.rs`. Do not reimplement the screenshot beside it.

For [missing artwork](features/artwork-missing.md), use the following sequence if CI saved the no-game screen under the missing-art title. The helper checks the center of each xtask capture and retries a stale frame up to twice.

```
cargo xtask launch --fixture artwork-missing && (
    trap 'cargo xtask cleanup' EXIT
    .cursor/skills/verify-armada-view/scripts/drive-artwork-missing.sh
)
```

`cargo xtask proof` records the no-game, selected-hero, and missing-art frames, plus `selection-change.mp4`, under `/opt/cursor/artifacts`. CI does not run it.

For the Apps, Performance, and expanded Settings recipes, use the redesign recorder. Run `cargo build -p armada-view`, then run `python3 scripts/capture-redesign.py`. In addition to Xvfb and xdotool, the recorder needs ImageMagick, FFmpeg, a WGPU adapter, and an Outer Wilds `library_hero.jpg` under `appcache/librarycache/753640/` in the Steam root. Pass `--steam-root <path>` to override `~/.local/share/Steam`. Pass `--encoder libx264` if FFmpeg lacks OpenH264.

The recorder copies installed desktop entries from the `DESKTOP_ENTRIES` list in [capture-redesign.py](../../../scripts/capture-redesign.py). Provide Plasma-visible entries in different categories, such as Gwenview and Dolphin, so the filter can narrow the grid. An empty catalog hides the picker.

If xtask can use WGPU but the recorder never reaches `Armada View - 753640`, check `target/redesign-evidence/shell.log`. The recorder isolates its data directories, which can hide the Vulkan driver manifest. For Lavapipe, set `VK_DRIVER_FILES` to the installed manifest path, for example `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json python3 scripts/capture-redesign.py --encoder libx264`.

Run the recorder once for the three recipes. It starts its own fixture and Xvfb, checks the visible game title before the first input, and stops its processes on exit. It uses neither the xtask stamp nor `.title.txt` files.

Check that the named frames, `walkthrough.mp4`, and logs remain in `target/redesign-evidence/`. Inspect the frames and check the control fixture log for Settings writes. If the window disappears, the recorder can keep saving blank frames. Check `shell.log` and preserve the evidence before restarting.

```
cargo xtask help
```
