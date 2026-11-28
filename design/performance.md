# Performance readings

Performance opens on frame pacing. Each of the other three sections is one tap away. Switching sections replaces the open sheet. The corner × dismisses the whole sheet, not just the last section. All readings in the design are examples. They do not describe the host running Figcraft.

| [Pacing](performance.png) | [CPU & GPU](performance-compute.png) | [Memory](performance-memory.png) | [Battery](performance-battery.png) |
| --- | --- | --- | --- |
| Frame rate, current frame time, 1% low, P99 frame time, and frame-time history against the target budget | CPU and GPU load, clock, temperature, and power in separate columns | System RAM used and total, game RSS, swap used and total, and GPU memory | Charge level, charging state, discharge rate, remaining time, and battery temperature |

## Color

The editable **Performance accents** collection pairs each category’s headline reading with its graph. Frame pacing uses mint (`#77DCCB`) for FPS, 1% low, and the frame-time trace. CPU and GPU load share blue (`#8ABFFF`). Memory usage uses lavender (`#C3A6F2`), and battery charge uses amber (`#E7BB7B`). These colors identify categories, not thresholds. Keep labels, units, and values readable without relying on hue. Leave navigation, gridlines, empty tracks, and unavailable readings neutral.

## Data for the implementation

[MangoHud's configuration](https://github.com/flightlessmango/MangoHud/blob/master/data/MangoHud.conf) lists the readings its HUD can show. Its [CSV writer](https://github.com/flightlessmango/MangoHud/blob/master/src/logging.cpp) exports a smaller set. Armada's `gamescope-session-plus/sessions.d/steam` enables Mangoapp support. That does not imply logging is active or that every driver exposes every sensor.

| Group | Source and interpretation |
| --- | --- |
| Frame pacing | Use the selected game's `fps` and `frametime`, never the lower panel's redraw rate. Plot the last 12 seconds. Show a target line only for a known game frame limit or presentation target. The example uses 16.7 ms for 60 Hz. |
| Low frame rate | In this design P99 is the 99th percentile of individual frame durations over the same window. Define 1% low as `1000 / P99_ms`. Use a complete window with at least 100 frames. Do not treat periodic HUD polling or averaged CSV rows as individual frames. Leave both values unavailable without per-frame data or a compatible provider statistic. |
| CPU and GPU | Map `cpu_load`, `gpu_load`, `cpu_mhz`, `gpu_core_clock`, `cpu_temp`, `gpu_temp`, `cpu_power`, and `gpu_power` by header. CPU clock is a reported aggregate, not a claim that all cores run at that frequency. Only show power from an identified rail. Do not add it to whole-device battery draw. |
| Memory | Use `ram_used`, `process_rss`, `swap_used`, and `gpu_vram_used` when supported. `/proc/meminfo` supplies system capacity, available RAM, and swap totals. Process RSS is not the whole game's process tree. Convert documented source units to GiB. For a known unified-memory GPU, say **Shared with system** rather than inventing dedicated VRAM. |
| Battery | Use the device's battery power-supply or UPower data. Prefer a reported time to empty. If estimating, use remaining energy divided by a stable discharge rate. Label the estimate. Do not show time to empty while charging, or infer battery temperature from a CPU sensor. |

## Missing or stale data

An absent game feed replaces the graph with [Frame data unavailable](performance-no-feed.png). Leave the section controls active because device readings can still be valid. An unsupported processor sensor reads **Not reported**. A measured zero, such as no swap in use, is a valid reading. Missing data is not zero.

Bind game-specific readings to the active session. On a game change, discard its frame history and percentile window. Break the line on gaps and stop displaying stale values. Do not turn on logging, modify a MangoHud preset, or write a hardware setting when the sheet opens.
