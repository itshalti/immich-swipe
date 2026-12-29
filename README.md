# Immich Swipe

A Linux desktop client for reviewing one random Immich photo or video at a time.
Version **0.1.0-beta.1** targets stable Immich 4.0.x. The [release checks](docs/beta-1-checks.md) used an isolated Immich 4.0.1 instance with synthetic media. Start with the offline demo.

## Build from source

Install Git, a recent stable Rust toolchain with Cargo, a C compiler, pkg-config,
GTK 4.12 or later with development files and its GStreamer media backend,
GStreamer codecs, and CA certificates. For sign-in across launches, install
libsecret's `secret-tool` and enable a Secret Service provider in your desktop session.

```sh
git clone --branch v0.1.0-beta.1 https://github.com/itshalti/immich-swipe.git
cd immich-swipe
cargo build --release --locked
./target/release/immich-swipe --demo
```

## Offline demo

`--demo` starts with three locally generated cards. It never loads credentials, contacts Immich or reads your photos. Trash and Undo only affect the demo queue. Restart demo resets the cards.

## Connect

```sh
./target/release/immich-swipe --read-only
# Normal mode allows immediate moves to trash with a suitably scoped key.
./target/release/immich-swipe
```

Unlike the demo, `--read-only` loads real library items. It blocks both trash and restore in the API client,
disables Trash in the interface and bypasses credential storage for the session.
Omit the flag for normal mode only when you intend to change the library.

Create an API key in Immich with `asset.read` and `asset.view`. Start with those
permissions for read-only review. Add `asset.delete` only to test trash and restore.
Immich does not scope this permission to reversible actions alone.

Enter your server URL and API key. Use HTTPS. HTTP transmits credentials in
clear text. Redirects are rejected, so enter the final address. The app saves
the address and key together in Secret Service after successful sign-in.
If saving fails, the current login is temporary. Connection returns to the
sign-in screen. It does not erase the saved login.

## Review

| Action | Controls |
| --- | --- |
| Keep in Immich | Drag right, Right arrow or Keep |
| Move immediately to Immich trash | Drag left, Left arrow or Trash |
| Undo a decision in this session | Ctrl+Z or Undo |
| Play, pause or replay | Space |
| Mute or unmute | M |
| Seek | Video timeline |

The client checks the trash setting before each deletion and sends a single
asset ID with `force: false`. A failed or negative check blocks the request.
The check and the operation are separate. Do not disable trash or empty it
during review. Restore depends on the item still being in trash. If a network
error leaves the result uncertain, verify it in Immich before retrying.

The app reads timeline metadata before shuffling. It downloads the current
preview or playback file to a private temporary file before displaying it.
The loading screen shows transfer progress. Cancel stops at a chunk boundary.
Use Retry or Skip afterwards. Cancellation leaves the item unchanged in Immich.
Large libraries and videos can take time. Limits are 64 MiB per photo preview
and 2 GiB per video. Review history lasts only for this session. Persistent
history, filters, totals and translations are planned after beta.

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Requires a GTK display. Uses a synthetic image and no real credentials.
cargo test --locked --bin immich-swipe -- --ignored
```

For the optional video check, set `IMMICH_SWIPE_TEST_VIDEO` to a short
local test clip (about two seconds) before running the GTK test.

Before merging to main, manually test the release binary against an isolated
Immich instance with disposable media. Record the server version, build,
steps and observed results. Verify sign-in, restart, review, undo, disabled
trash and network errors. Never test destructive actions on personal files.
