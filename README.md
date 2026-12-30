# Immich Swipe

A Linux desktop client for reviewing one random Immich photo or video at a time.
Version **1.0.3** supports stable Immich 4.0.x. The [video release checks](docs/1.0.3-checks.md) used an isolated Immich 4.0.1 server with generated media. The [1.0.0 checks](docs/1.0-checks.md) covered both 4.0.0 and 4.0.1. Start with the offline demo.

## Build from source

Install Git, a recent stable Rust toolchain with Cargo, a C compiler, pkg-config,
GTK 4.12 or later with development files and its GStreamer media backend,
GStreamer codecs, and CA certificates. For sign-in across launches, install
libsecret's `secret-tool` and enable a Secret Service provider in your desktop session.

```sh
git clone --branch main https://github.com/itshalti/immich-swipe.git
cd immich-swipe
cargo build --release --locked
./target/release/immich-swipe --demo
```

## Appearance

Use the sun or moon button on the sign-in or review screen to switch themes without leaving the current item. The default is dark. The choice is saved in `$XDG_CONFIG_HOME/immich-swipe/theme` (normally `~/.config/immich-swipe/theme`), separately from review progress.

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
permissions for read-only review. Add `asset.delete` only if you want to move items to trash and restore them.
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
| Skip until next session | Up arrow or Skip |
| Undo a decision in this session | Ctrl+Z or Undo |
| Play, pause or replay | Space |
| Mute or unmute | M |
| Seek | Video timeline |
| Save photo or video to this computer | Download icon beside the filename |

Space resumes a paused video or restarts a finished video from the beginning.
To save a local copy, choose a new filename in the save dialog. Existing files
are preserved. Add `asset.download` to your API key and reconnect to save original
photos. Without this permission, the dialog offers the displayed preview instead.
The video copy uses the current playback file, which Immich may have
transcoded. Saving leaves the review decision unchanged.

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
and 2 GiB per original photo or video.

## Filters and history

Use Filters to start a new selection by type, album (requires `album.read`), creation
date in UTC or original file size in whole MiB. Bounds include both ends.
Blank fields have no limit. Missing required metadata excludes that item.
Exclude favorites also checks the star immediately before a move to trash.
A change between this check and the move is still possible.

Keep hides the item across selections and restarts. Skip lasts until disconnect
or exit. Undo works across selections in the current session and returns to
the selection where the decision was made. Stats shows reviewed, kept, skipped,
sent to trash and volume for the selection, session and all time. Volume counts
moves to trash after undo, not disk space reclaimed. Unknown sizes are listed
separately. To review kept items again, open Stats, tick the confirmation and
choose Reset kept history. This preserves totals and leaves Immich unchanged.

Normal mode saves kept IDs and counters in SQLite under
`$XDG_DATA_HOME/immich-swipe` (usually `~/.local/share/immich-swipe`).
History is local to this computer and server URL. With `user.read` keys for
the same account share history. Otherwise each key ID has its own history.
Changing this permission switches profiles. Demo and read-only sessions use
temporary history only. If a local save fails after a server change, check
Immich before reconnecting. The change may be missing from totals and undo.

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

## Interface language

Immich Swipe uses the desktop language. The application includes English,
Russian, German, French, Spanish, Italian, Brazilian Portuguese, Simplified
Chinese, Japanese and Korean. Unsupported languages fall back to English.
Install fonts covering the scripts you use. Album and media names come
directly from Immich and are never translated.

To try a language for one launch, run `LANGUAGE=ru ./target/release/immich-swipe --demo`.
Available codes are `en ru de fr es it pt zh ja ko`. Dates use the same
year-month-day order in every language. Size filters take whole MiB.
See the [localization checks](docs/language-checks.md).
