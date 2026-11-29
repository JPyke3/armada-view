# Armada View redesign captures

[Watch the native walkthrough](walkthrough.mp4). The video shows the Apps picker and launch failure, all Performance sections, the six Settings groups, a fan point edit, a lighting edit, and Ambient wake.

| Area | Screens |
| --- | --- |
| Game | [Artwork](game.png), [no game](no-game.png), [ambient](ambient.png) |
| Apps | [All apps](apps.png), [category picker](categories.png), [filtered apps](apps-filtered.png), [launch failure](launch-failed.png) |
| Performance | [Frame pacing](performance-pacing.png), [no feed](performance-no-feed.png), [CPU & GPU](performance-compute.png), [memory](performance-memory.png), [battery](performance-battery.png) |
| Settings | [Group overview](settings.png), [game profiles](game-profiles.png), [power profiles](power-profiles.png), [cooling](cooling.png), [input and lights](input-and-lights.png), [displays](displays.png), [system](system.png) |
| Editors | [Fan curve](fan-curve.png), [fan draft](fan-draft.png), [stick lighting](stick-lighting.png), [changed hue](stick-lighting-edited.png), [ambient controls](ambient-controls.png), [bottom display information](bottom-display-info.png) |

These are captures of the iced application at the Thor's bottom-panel size. The isolated X server provides no bottom Gamescope session, so the app launch fails without opening anything. The walkthrough uses local Steam artwork, a synthetic MangoHUD trace, and a mock Armada Control socket. The fan and light changes stay in the fixture.

To record again, build `armada-view` and run `python3 scripts/capture-redesign.py` from the repository root. The recorder needs Xvfb, xdotool, ImageMagick, FFmpeg, an iced WGPU adapter such as Mesa Lavapipe, and a Steam library cache with the Outer Wilds hero. Use `--encoder libx264` if FFmpeg does not provide OpenH264. The recorder writes PNGs, MP4, and RPC logs to `target/redesign-evidence` by default.
