# Armada View companion protocol

The companion listens on the Linux Unix stream socket `/run/armada/view/control.sock`. `Client::system()` uses that path. `Client::at(path)` selects a separate socket for tests and fixtures. The image keeps a symlink at `/run/armada/view-control.sock` for older clients. The root-only `/run/armada/control.sock` is unchanged.

## Request and response

Send one UTF-8 JSON object followed by LF. The maximum frame size is 1 MiB including LF. Connections carry one request and one response, then close. The request uses the original Decky method name and a positional argument array:

```json
{"method":"get_rgb","args":[]}
```

A success contains the original Decky result. JSON `null` is a valid result, such as `get_rgb` on a device without RGB hardware:

```json
{"ok":true,"result":null}
```

An error contains a code and a message:

```json
{"ok":false,"code":"locked","error":"Armada Control needs an unlocked game session"}
```

| Code | Meaning |
| --- | --- |
| `locked` | The active game session is locked, unconfirmed, or missing a fresh unlock heartbeat. |
| `forbidden` | The Unix peer UID does not match the session account. |
| `unavailable` | The method is not exposed by this bridge. The client also returns `Unavailable` if the socket is missing or no process listens on it. |
| `invalid_request` | The frame or arguments are invalid. |
| `busy` | A previous companion request did not finish before the queue timeout. |
| `failed` | The Decky operation failed. |

The Rust client returns the `result` value on success. It never retries a write. A lost connection does not prove the operation failed.

## Allowlist

Argument order and result types come from the pinned [Decky bindings](https://github.com/JPyke3/armada/blob/9912d18de645357d17bf870fcbfb410cef1b0328/decky/armada-control/src/backend.ts) and [Decky types](https://github.com/JPyke3/armada/blob/9912d18de645357d17bf870fcbfb410cef1b0328/decky/armada-control/src/types.ts). Device support still depends on upstream capability checks.

| Area | Methods |
| --- | --- |
| Device state | `get_config`, `get_current_temp` |
| Power and fan settings | `save_power_profile`, `get_fans_state`, `save_fan_curves`, `set_charging_fan_pwm`, `reapply_perf` |
| RGB | `get_rgb`, `set_rgb` |
| Bottom screen | `get_bottom_screen_active`, `set_bottom_screen_brightness`, `set_bottom_screen_brightness_sync`, `set_bottom_screen_enabled` |
| Panel timing | `get_panel_calibration`, `get_panel_rate`, `calibrate_panel`, `step_panel`, `set_panel`, `save_panel` |
| Input | `set_controller_type`, `set_gyro_enabled`, `set_gyro_orientation`, `set_swipe_gestures_enabled` |
| System | `set_ssh_enabled`, `set_mtp_enabled`, `set_desktop_mode`, `set_sleep_mode`, `get_sleep_logs_enabled`, `set_sleep_logs_enabled` |

`get_config` and `save_power_profile` return `Config`. A power save takes the profile ID and a single profile. View reads installed games from local Steam manifests under the session account. A fan save takes an object of changed curves keyed by ID and a separate array of IDs to delete. `get_fans_state` and `save_fan_curves` return `CurvesState`. Calling `set_bottom_screen_enabled` with `false` can stop the service hosting Armada View.

The companion cannot save Steam compatibility policy or game tweaks, restart Game Mode, drive the controller calibration session, or set the lock state. Steam and Decky retain ownership of those operations and their background watchers.

## Session authorization

The bridge checks Linux `SO_PEERCRED` and permits only the configured session UID. It requires the same local Gamescope Wayland login on the active `seat0` and an unlocked logind state. Desktop sessions do not qualify.

The existing Decky lock watcher mirrors Steam's lock to Gamescope. It also renews an unlock lease every 750 ms after Steam services initialize and the display mirror succeeds. The lease expires two seconds after the observation, including time spent suspended. Lock, suspend, missing state, and watcher teardown revoke access or stop renewal. The companion socket has no route that can renew the lease. The bridge trusts the existing Decky frontend and backend channel for the watcher report.

A companion request rechecks the lease and session immediately before calling the Decky method. The bridge does not cancel an upstream operation already admitted when the session locks. It suppresses that operation's result when it observes the lock before replying. `get_current_temp` can probe the gate without loading the full configuration.
