---
name: verify-armada-view
description: "Drive the armada-view second-screen shell the way a user does. Launch the iced window against a mock Armada game-mode fixture and capture the window title plus a screenshot. Use when changing the shell, the host snapshot, the library artwork, or this harness."
---

# Verify armada-view

The surface is one iced window. The user reads the phase in the window title and on the panel. While the host is presenting, the title is the artwork suffix and the panel is the game artwork. The stable handle is the window title. The screenshot is the pixel record of the same moment.

Run every command from the repository root.

## Launch

Build once, then start an isolated instance:

```
cargo xtask launch --fixture waiting
```

Fixtures are `waiting`, `presenting`, `absent`, `dark`, `suspended`, `artwork-selected`, `artwork-missing`, and `ambient-mode`. `launch` writes a device profile in the same `printf %q` form as `/usr/libexec/armada/device-env`, and writes `armada-bottom-env` when the fixture has a bottom compositor. It starts Xvfb, starts `armada-view` on that display, and waits until the title contains the fixture's phase.

Every Xvfb launch sets `ARMADA_VIEW_STEAM_ROOT` to `steam` under the runtime directory. `artwork-selected`, `artwork-missing`, and `ambient-mode` also set `ARMADA_VIEW_SELECTION` to `selection` under that directory. The selection file is absent until a drive writes it, so those fixtures become ready on `Armada View - No game`. `presenting` uses that same title. `waiting` stays `Waiting for bottom screen`.

Ready means the title is already the fixture phase. A process that exists with the title `Armada View - Starting` is not ready.

The stamp is `target/verify-run/instance.json`. The runtime directory is `target/verify-run/runtime`. `launch` refuses when that stamp's pid is still alive.

`cargo xtask ci` and `cargo xtask verify` always use this Xvfb path.

On a device, with game mode up so `bottom-gamescope` has written `$XDG_RUNTIME_DIR/armada-bottom-env`:

```
cargo xtask launch --hardware
```

That runs `/usr/bin/armada-run-bottom -- target/debug/armada-view` when `armada-run-bottom` is on `PATH`. The script lives at `system_files/usr/bin/armada-run-bottom`. Its usage is `armada-run-bottom [--defaults] -- <command> [args...]`. `--defaults` sets a KDE session for Plasma, so this launch does not pass it. The script sources `armada-bottom-env` and execs the view. The view then opens on `WAYLAND_DISPLAY`, which that file sets to `gamescope-secondary`. `drive` and `verify` refuse this instance. They need the Xvfb fixture. CI never passes `--hardware`.

Tear the instance down with `cargo xtask cleanup`. Cleanup kills the stamped pids and deletes the runtime directory. It leaves `target/verify-evidence/`.

## Doctor

```
cargo xtask doctor
```

Doctor fails unless the stamped pid is alive, its command line contains `armada-view`, `ARMADA_VIEW_RUNTIME_DIR` matches the stamp, `DISPLAY` matches the stamp, `WAYLAND_DISPLAY` is unset, and a visible window title contains `Armada View`. Run doctor before every drive.

## Drive

The harness is `cargo xtask`. It drives the real binary. It does not call `reduce` or set the host in process.

```
cargo xtask drive shell-phase
cargo xtask drive shell-power
cargo xtask drive artwork-selected
cargo xtask drive artwork-missing
cargo xtask drive ambient-mode
```

`drive` reads the feature file, acts on the running window, and writes evidence under `target/verify-evidence/<feature>/`. A drive without a launch is a failure.

`cargo xtask verify --feature <id>` runs launch, doctor, drive, and cleanup for one feature. `cargo xtask verify --all` runs all five features. `cargo xtask ci` runs fmt, clippy `-D warnings`, tests, `host-check`, and the same five features.

## Evidence

Each capture writes `<name>.title.txt`, `<name>.png`, and an `actions.log` line with the title and the png path. The png is the window, not the whole X server. Proof is the title file and the png together. The title file is the action result. A phase screen's png shows that phase label. Selected artwork shows the hero and the cached logo, or the game name when the logo is absent. Missing artwork shows the name and `Artwork unavailable`.

Mocks are the fixture files in the runtime directory. They stand in for Armada's device profile, the bottom-gamescope environment file, and the proposed power feed. The feed file is not written by Armada today. The shell keeps the last good snapshot when a read fails, so a proof that only checks the title after a partial write is invalid. The harness replaces files by rename.

This run used Xvfb and `WINIT_UNIX_BACKEND=x11`. The device will not do those steps. On a device, `armada-run-bottom` sources `armada-bottom-env`, which sets `WAYLAND_DISPLAY` to `gamescope-secondary`. The bottom touchscreen arrives as a gamescope passthrough touch, and `/usr/libexec/armada/device-env` prints the profile. Those steps stay unverified until a run on the device covers them.

## Cleanup

```
cargo xtask cleanup
```

Cleanup kills the pid and the Xvfb pid recorded in the stamp. It does not kill by process name. It deletes `target/verify-run/` and keeps `target/verify-evidence/`. After cleanup, the evidence paths above must still exist. Confirm that before calling the run done.

## Helpers

`cargo xtask` is the helper. The alias is in `.cargo/config.toml`. The implementation is `xtask/src/main.rs`. Do not reimplement the screenshot beside it.

`cargo xtask proof` records the no-game, selected-hero, and missing-art frames, plus `selection-change.mp4`, under `/opt/cursor/artifacts`. CI does not run it.

```
cargo xtask help
```
