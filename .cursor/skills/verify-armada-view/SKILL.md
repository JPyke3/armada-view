---
name: verify-armada-view
description: "Drive the armada-view second-screen shell the way a user does. Launch the iced window against a mock Armada game-mode fixture, click the panel, and capture the window title plus a screenshot. Use when changing the shell, the host snapshot, or this harness."
---

# Verify armada-view

The surface is one iced window. The user reads the phase in the window title and on the panel, and taps the panel. The stable handle is the window title. The screenshot is the pixel record of the same moment.

Run every command from the repository root.

## Launch

Build once, then start an isolated instance:

```
cargo xtask launch --fixture waiting
```

Fixtures are `waiting`, `presenting`, `absent`, `dark`, and `suspended`. `launch` writes a device profile in the same `printf %q` form as `/usr/libexec/armada/device-env`, and writes `armada-bottom-env` when the fixture has a bottom compositor. It starts Xvfb, starts `armada-view` on that display, and waits until the title contains the fixture's phase.

Ready means the title is already the fixture phase. A process that exists with the title `Armada View - Starting` is not ready.

The stamp is `target/verify-run/instance.json`. The runtime directory is `target/verify-run/runtime`. `launch` refuses when that stamp's pid is still alive.

`cargo xtask ci` and `cargo xtask verify` always use this Xvfb path.

On a device, `cargo xtask launch --hardware` looks for `armada-launch-bottom` on `PATH`. That command is not in JPyke3/armada. `system_files/usr/bin` has `armada-run-bottom` and does not have `armada-launch-bottom`. `system_files/usr/libexec/armada` has no launch-bottom script either. They are not the same file. `armada-run-bottom` is the client launcher that exists. Its usage is `armada-run-bottom [--defaults] -- <command> [args...]`. It reads `$XDG_RUNTIME_DIR/armada-bottom-env`, which `bottom-gamescope-ready` writes, and execs the command. With `--defaults` it also sets a KDE Wayland environment before sourcing that file. The game-mode unit runs `armada-run-bottom -- /usr/libexec/armada/armada-plasma-session bottom`. xtask does not call `armada-run-bottom` under the name `armada-launch-bottom`, and it does not guess arguments for a binary whose source is not in the repo. `--hardware` fails closed with that finding. CI never passes `--hardware`.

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
cargo xtask drive shell-tap
cargo xtask drive shell-power
```

`drive` reads the feature file, acts on the running window, and writes evidence under `target/verify-evidence/<feature>/`. A drive without a launch is a failure.

`cargo xtask verify --feature <id>` runs launch, doctor, drive, and cleanup for one feature. `cargo xtask verify --all` runs the three features. `cargo xtask ci` runs fmt, clippy `-D warnings`, tests, `host-check`, and `verify --all`.

## Evidence

Each capture writes `<name>.title.txt`, `<name>.png`, and an `actions.log` line with the title and the png path. The png is the window, not the whole X server. Proof is the title file and the png together. The title file is the action result. The png must show the same phase text.

Mocks are the fixture files in the runtime directory. They stand in for Armada's device profile, the bottom-gamescope environment file, and the proposed power feed. The feed file is not written by Armada today. The shell keeps the last good snapshot when a read fails, so a proof that only checks the title after a partial write is invalid. The harness replaces files by rename.

This run used Xvfb, an XTEST pointer click, and `WINIT_UNIX_BACKEND=x11`. The device will not do those steps. On a device, `armada-run-bottom` sources `armada-bottom-env`, which sets `WAYLAND_DISPLAY` to `gamescope-secondary`. The bottom touchscreen arrives as a gamescope passthrough touch, and `/usr/libexec/armada/device-env` prints the profile. Those steps stay unverified until a run on the device covers them. `armada-launch-bottom` is not that run, because that command is not in the Armada tree.

## Cleanup

```
cargo xtask cleanup
```

Cleanup kills the pid and the Xvfb pid recorded in the stamp. It does not kill by process name. It deletes `target/verify-run/` and keeps `target/verify-evidence/`. After cleanup, the evidence paths above must still exist. Confirm that before calling the run done.

## Helpers

`cargo xtask` is the helper. The alias is in `.cargo/config.toml`. The implementation is `xtask/src/main.rs`. Do not reimplement the click or the screenshot beside it.

```
cargo xtask help
```
