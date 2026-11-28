# armada-view

Second-screen shell for Armada game mode. The host model lives in `crates/core`. The iced window lives in `crates/shell`.

```
cargo xtask ci
```

That command formats, runs clippy, runs the tests, exhausts the host state machine, and drives the window against a mock game-mode fixture.
