# Game frame timing

The [R1 MangoApp package](https://github.com/JPyke3/armada/tree/367a4f873adecbbef05e2de3f58f34ce4305d36d/packages/mangohud) includes patch 0012. The Steam session sets `ARMADA_VIEW_FRAME_EXPORT=1` on dual-screen devices. MangoApp remains the sole reader of Gamescope's queue, including when the overlay is hidden.

MangoApp atomically replaces `$XDG_RUNTIME_DIR/armada-view-frames/<appid>/gamescope.csv` at most twice per second during play. Each row contains a measured app frame time in milliseconds and cumulative elapsed nanoseconds. The file contains up to 12 seconds or 3,000 frames. A change of app or a gap longer than three seconds starts a new history. The interval spanning that gap is discarded.

The final row carries the active limit from `GAMESCOPE_FPS_LIMIT_FEEDBACK` in [Gamescope patch 0052](../gamescope/README.md), with zero for no reported limit. The legacy `GAMESCOPE_FPS_LIMIT` request can stay unchanged when Steam adjusts the cap over Wayland.

The final row also carries `process_rss` in GiB for the process that owns the game window. MangoApp leaves it blank when the PID or resident page count is unavailable. Older snapshots without this column still work.

The final row includes the output refresh rate in Hz as `display_refresh` and the active Gamescope filter as `upscaler`. Zero Hz and a filter of -1 mean unavailable. Older exporters omit these fields. The frame limit and display refresh rate can differ.

View reads fresh snapshots for the running game and excludes intervals that cross a wake or game change. It averages the most recent second for frame rate. The minimum and maximum cover the frame times in the visible trace.

The Flatpak needs read access to `xdg-run/armada-view-frames`. Periodic MangoHud CSV logs remain a fallback for frame rate and frame time.

## Verify on a device

Leave Steam's overlay hidden. Open **Performance** and tap **3**. Change the frame limit in Steam and check that the readings follow the game. Tap **4** twice. Check the display refresh rate against the current output mode and the upscaler against the active filter.

Suspend and wake while the graph is open. Check that the chart starts fresh. Switch games and check that the first interval excludes time spent in the previous game. A short hitch during play should stay visible.
