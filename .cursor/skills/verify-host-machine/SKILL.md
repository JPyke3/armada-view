---
name: verify-host-machine
description: "Exhaust armada-view's host state machine on the real reduce function. Use when editing crates/core/src/host.rs, the host transition tests, or the snapshot rules for the bottom compositor."
---

# Verify the host machine

A wrong `BottomLost` transition leaves the panel presenting after the bottom gamescope has gone. `visible` follows the link. While that phase is presenting, the window title is the artwork suffix. Any other phase uses its phase label in the title.

The property is: from a presenting host, `BottomLost` clears `presentation`, and applying any one host event a second time does not change the result of the first application.

The check enumerates the real `reduce` function. The state space is the product of unknown, no-secondary, two panels, three link values, three output powers, and three system powers. No Rust verifier is installed, so the check is exhaustive execution of `crates/core/src/host.rs` rather than a separate model. A TLA+ model would be a second copy of `reduce` and would drift.

## When a change touches this

Run the check when a diff edits any of these:

- `crates/core/src/host.rs`, functions `reduce`, `observe`, `visible`, and `Host::presentation`
- `crates/core/tests/host_machine.rs`

A parser-only change in `crates/core/src/parse.rs` can stay out of this check unless it changes the words `observe` accepts for `output` and `system`.

## Run

From the repository root:

```
cargo xtask host-check
```

That runs `cargo test -p armada-view-core --test host_machine`. The direct assertion is `bottom_lost_clears_presentation`. The table in `spec` is the rest of the transition list, and `every_transition_matches_the_table_and_is_idempotent` checks both the table and idempotence. `spec` must not call `reduce`.

## Read a failure

A real bug is a transition that breaks `bottom_lost_clears_presentation` or disagrees with `spec` when you did not mean to change the rule.

The counterexample for a `BottomLost` that returns the host unchanged:

1. Start from `Host::Unknown`.
2. Apply `Profile` for the Thor secondary panel.
3. Apply `BottomReady` for `gamescope-secondary`. `presentation()` is `Some`.
4. Apply `BottomLost`.
5. `presentation()` is still `Some`, and the link is still `Up`.

`host-check` then fails at `assertion failed: down.presentation().is_none()` in `bottom_lost_clears_presentation`. The table failure names the state `Secondary { panel: Thor, link: Up(Secondary), ... }` and the event `BottomLost`.

A modeling error is a new enum variant that the table does not name. `spec` and the arrays in `states` and `events` stop compiling, or a new `OutputPower` word never appears in the grid. Update the table in the same change as `reduce`. Do not delete `bottom_lost_clears_presentation` to silence a real `BottomLost` bug.

After the intended rule and the table match, run `cargo xtask host-check` on that commit. Move the sync commit below only after that run passes and you have read `reduce` against the test. A failing check is a finding. Do not weaken the assertion to make it pass.

## Coverage

Checked: `reduce`, `observe`'s fold order, `visible` precedence (suspended, then output off, then the link), and `presentation` being `LeftAlone` whenever the link is up.

Not checked: the iced window, Xvfb, gamescope, the DRM lease, touch passthrough, and suspend on hardware. The feed file's effect on `visible` is checked through `observe` in this test. Delivery of that file by Armada is not.

Sync commit: `693edd449f9d4a66512f169c88229b7ffbda3fe2`

That SHA is the commit whose `crates/core/src/host.rs` this check was last confirmed against. The file is unchanged since `1dae39c`, and no newer code writes `Host` except `observe`. `cargo xtask ci` on `693edd4` passed, including `host-check`. A scratch `BottomLost` that returned the host unchanged failed `bottom_lost_clears_presentation` on that same `reduce` before the cherry-pick onto main. Replace the SHA only after a passing `cargo xtask host-check` on a newer commit that still describes `reduce`.
