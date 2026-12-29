# Post-beta checks

Build `f47c083` on Linux, Rust release profile. All media and mock responses
were synthetic. The test network contained only loopback.

- `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings`
  and `cargo build --release --locked --offline` passed.
- `cargo test --release --locked --offline` passed 18 library and 5 session
  tests. These cover paging, album requests, unknown and changed favorites,
  ranges, failed operations, undo across selections, profile isolation, and
  reopening a temporary SQLite database.
- The separate GTK test with `--bin immich-swipe -- --ignored` passed on
  Broadway. A generated WebM advanced, paused, resumed and ended without
  triggering a decision.

## Interactive release check

Used the release binary with `--demo` on a private Xvfb display. Sent keys
and clicks with xdotool and inspected the resulting windows.

1. Right, Up, Left yielded 3 reviewed, 1 kept, 1 skipped and 1 simulated
   trash move of 3 MiB. The progress bar showed zero left.
2. Ctrl+Z returned the card. Statistics showed 2 reviewed, 1 kept, 1 skipped,
   0 trashed and 0 B in all three columns.
3. Reset was disabled until confirmation. After reset, applying a 1 MiB
   maximum with favorites excluded showed only Dusk. Selection counters
   restarted at zero. Session and all-time counts remained at 2 reviewed.

Before merging to main, repeat the connection and media checks in the README
on a disposable Immich 4.0.x installation. Neither the mock nor the offline
demo verifies server-side album filtering or real restore behavior.
