# Game frame timing

The [R1 MangoApp package](https://github.com/JPyke3/armada/tree/34be836474a3fb94eda065d2fcdddf52767aaa6a/packages/mangohud) includes patch 0012. The Steam session sets `ARMADA_VIEW_FRAME_EXPORT=1` on dual-screen devices. MangoApp remains the sole reader of Gamescope's queue, including when the overlay is hidden.

MangoApp atomically replaces `$XDG_RUNTIME_DIR/armada-view-frames/<appid>/gamescope.csv` at most twice per second during play. Each row contains a measured app frame time in milliseconds and cumulative elapsed nanoseconds. The final row carries the current Gamescope FPS limit, with zero for no reported limit. The file contains up to 12 seconds or 3,000 frames. A change of app or a three-second gap starts a new history.

The final row also carries `process_rss` in GiB for the process that owns the game window. MangoApp leaves it blank when the PID or resident page count is unavailable. Older snapshots without this column still work.

View reads fresh snapshots for the running game and excludes intervals that cross a wake or game change. It averages the most recent second for frame rate. After 100 consecutive frames, P99 is the nearest-rank 99th percentile of frame time. The 1% low is 1,000 divided by the mean duration in milliseconds of the slowest 1% of frames, rounding the sample count up.

The Flatpak needs read access to `xdg-run/armada-view-frames`. Periodic MangoHud CSV logs remain a fallback for frame rate and frame time. They cannot establish per-frame percentiles or the active limit.
