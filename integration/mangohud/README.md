# Export game frame times for Armada View

Armada's stock MangoApp receives game frame intervals over a queue with one reader. Armada View does not read that queue. Gamescope's stats pipe reports compositor repaint rate, not game frames.

Apply `0001-export-armada-view-app-frames.patch` after Armada's bundled MangoHud v0.8.4 patches. It lets the existing MangoApp reader publish the app-frame intervals it already receives. It does not start logging, change the overlay, or open a second queue reader. The exporter uses the primary Gamescope app ID and ignores the Steam shell and invalid intervals.

To enable it, build MangoApp with the patch and set `ARMADA_VIEW_FRAME_EXPORT=1` in MangoApp's session environment before it starts. It will publish bounded snapshots to `$XDG_RUNTIME_DIR/armada-view-frames/<appid>/gamescope.csv`. Armada View accepts fresh snapshots for the running app ID only. The Flatpak needs read access to `xdg-run/armada-view-frames`.

Without a patched MangoApp, the per-game MangoHud CSV source remains available. Frame pacing stays unavailable if neither source is fresh.
