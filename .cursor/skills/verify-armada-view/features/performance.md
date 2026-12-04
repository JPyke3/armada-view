# Performance

Performance shows frame pacing, CPU and GPU, memory, and battery on the bottom screen. Frame pacing shows an empty state when it has no feed for the running game.

## Sub-features

- `performance-pacing` shows the no-feed state or the running game's frame pacing chart.
- `performance-sections` switches between **Frame pacing**, **CPU & GPU**, **Memory**, and **Battery**.

## How to get to it (user POV)

- Tap **Open controls**, then **Performance** in the footer. Switch sections in the Performance screen.
- To see the frame pacing chart on a device, run a game with [per-game MangoHUD CSV logging or the optional MangoApp exporter](../../../../README.md#performance-overlay). Enabling the HUD alone does not supply frame data to Armada View.

## Driving it with the redesign recorder

Preconditions:

- Build and check the recorder prerequisites in [Helpers](../SKILL.md#helpers).

- **Inspect Performance before and after telemetry arrives.** Run `python3 scripts/capture-redesign.py`. In `target/redesign-evidence/`, compare `performance-no-feed.png` and `performance-pacing.png`. Check `performance-compute.png`, `performance-memory.png`, and `performance-battery.png` for section changes.
- **Check only the frame pacing trace.** With no stamped instance and a WGPU adapter, run `cargo xtask performance-preview`. Read `target/verify-evidence/performance-overlay/performance.title.txt` and `performance.png`. The title is `Armada View - Performance`, and the screenshot shows the synthetic trace.

## Gotchas

- The synthetic trace checks rendering. It does not prove that MangoHUD produces a feed on the device or that all hardware sensors are available.
