# Performance

Performance shows frame pacing, CPU and GPU, memory, and battery on the bottom screen. Frame pacing shows an empty state when it has no feed for the running game.

## Sub-features

- `performance-pacing` shows the no-feed state or the running game's frame pacing chart.
- `performance-sections` switches between **Frame pacing**, **CPU & GPU**, **Memory**, and **Battery**.

## How to get to it (user POV)

- Tap **Open controls**, then **Performance** in the footer. Switch sections in the Performance screen.
- On a device, start a game with the [MangoApp exporter](../../../../integration/mangohud/README.md) or [per-game MangoHUD CSV logging](../../../../README.md#performance-overlay). With manual logging configured, press `Left Shift+F2` in the game to start recording. Enabling the overlay alone does not start logging.

## Driving it with the redesign recorder

Preconditions:

- Build and check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Inspect Performance before and after telemetry arrives.** Run `python3 scripts/capture-redesign.py`. In `target/redesign-evidence/`, check that `No recent frame data for this game.` in `performance-no-feed.png` gives way to a trace in `performance-pacing.png`. Check `performance-compute.png`, `performance-memory.png`, and `performance-battery.png` for section changes.
- **Check only the frame pacing trace.** With no stamped instance and a WGPU adapter, run `cargo xtask performance-preview`. Read `target/verify-evidence/performance-overlay/performance.title.txt` and `performance.png`. The title is `Armada View - Performance`, and the screenshot shows the synthetic trace.

## Gotchas

- Frame pacing prefers the exporter over CSV logs. The data must match the running app ID and update after the game is detected. If updates stop for more than three seconds, the no-data message returns. Browsing the library alone shows `No active game.`
- On a dual-screen R1 device, leave the Steam overlay hidden. Check that FPS and frame time populate during play and that P99 and 1% low appear after 100 samples. Change the cap and confirm the legend follows it.
- The synthetic trace checks rendering. It does not prove that MangoHUD produces a feed on the device or that all hardware sensors are available.
