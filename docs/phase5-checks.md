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

## Immich 4.0.1 release check

Tested dev `680303d` with the same release binary before and after the
locked build (SHA-256 `df823e2fe1e3ab616e2b7c42f14abaef2092292539769ce98592f1d08081c486`).
The 24 tests, formatting and Clippy passed again. Used a separate loopback-only
network, PostgreSQL 19, VectorChord, Valkey 9, a temporary Secret Service and
an Xvfb screen. Used xdotool to interact with GTK, inspected window captures
and checked the three generated assets by ID through the local Immich API.

- The unreachable port and invalid key showed different errors. Valid login
  opened an empty selection. Relaunch connected from the temporary keyring.
- Two JPEG patterns in Charts and one seven-second MP4 yielded three cards.
  Charts through February 2026 with favorites excluded showed just chart.jpg.
- Disabled server trash after loading the photo. Left blocked Trash and all
  three assets stayed out of trash. Enabled it, retried and kept the photo.
- Clearing filters and setting a 1 MiB minimum selected only the MP4.
  A left drag moved just that video to trash. Stats showed 5.38 MiB for
  5,640,233 bytes. Ctrl+Z restored it. Up skipped it. Stats showed 0 B,
  one kept, one skipped and zero trashed.
- After closing the test window and relaunching, two cards remained. Undo
  was disabled, session counters were zero and all-time counts persisted.
  Videos showed the previously skipped MP4 and Space paused playback.
- Confirmed reset and cleared filters. Three cards returned. The API showed
  all three outside trash with the original favorite still marked.

Audio output was not assessed. The clip had a silent track. Xvfb ran without
a window manager, so closing the X window terminated the client connection.
