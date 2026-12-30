# Armada View redesign captures

[Watch the native walkthrough](walkthrough.mp4). The video shows the Apps picker and launch error, the previous Performance tabs, the six Settings groups, fan curve discard and save, a lighting edit, brightness sync, and Ambient wake.

| Area | Screens |
| --- | --- |
| Game | [Artwork](game.png), [no game](no-game.png), [ambient](ambient.png) |
| Apps | [All apps](apps.png), [category picker](categories.png), [filtered apps](apps-filtered.png), [launch failure](launch-failed.png) |
| [Previous Performance tabs](../../../README.md#performance-overlay) | [Frame pacing](performance-pacing.png), [no feed](performance-no-feed.png), [CPU & GPU](performance-compute.png), [memory](performance-memory.png), [battery](performance-battery.png) |
| Settings | [Group overview](settings.png), [game profiles](game-profiles.png), [power profiles](power-profiles.png), [cooling](cooling.png), [input and lights](input-and-lights.png), [displays](displays.png), [system](system.png) |
| Fan curve | [Original](fan-curve.png), [exact values](fan-exact.png), [adjusted by touch](fan-stepped.png), [review](fan-draft.png), [reverted](fan-reverted.png), [dragged](fan-edited.png), [reopened after saving](fan-saved.png) |
| Lighting | [Stick lighting](stick-lighting.png), [changed hue](stick-lighting-edited.png) |
| Display | [Brightness sync](brightness-synced.png), [manual brightness](brightness-editor.png), [first adjustment](brightness-edited.png), [second adjustment](brightness-edited-again.png), [ambient controls](ambient-controls.png), [bottom display information](bottom-display-info.png) |

These captures show the native app at the Thor's bottom-panel size. The isolated X server has no bottom Gamescope session, so the app launch fails safely. For successful launches and switching, use the [Gamescope checks](../../../integration/gamescope/README.md). The walkthrough uses local Steam artwork, a synthetic periodic MangoHUD trace, and a mock Armada Control socket. Periodic samples leave 1% low blank. The device controls change only the fixture.

To record again, build `armada-view` and run `python3 scripts/capture-redesign.py` from the repository root. The recorder needs Xvfb, xdotool, ImageMagick, FFmpeg, an iced WGPU adapter such as Mesa Lavapipe, and a Steam library cache with the Outer Wilds hero. Use `--encoder libx264` if FFmpeg does not provide OpenH264. The recorder writes PNGs, MP4, and RPC logs to `target/redesign-evidence` by default.
