# armada-view

Second-screen shell for Armada game mode. The host model lives in `crates/core`. The iced window lives in `crates/shell`.

```
cargo xtask ci
```

That command formats, runs clippy, runs the tests, exhausts the host state machine, and drives the window against a mock game-mode fixture.

## Ambient mode

After 60 seconds without input in Armada View, the panel turns black and shows the selected game's Steam logo in very dark grayscale. If the game has no cached logo, the panel is entirely black. Touch the panel, move the pointer, or press a key in the window to restore the artwork.

Set `ARMADA_VIEW_AMBIENT_SECONDS` to a positive whole number of seconds before launching Armada View to change the timeout.

Run `cargo xtask verify --feature ambient-mode` to capture both states with a test logo. The comparison is at `target/verify-evidence/ambient-mode/active-and-ambient.png`.
