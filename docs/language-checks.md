# Interface language verification

Linux release build `5b1e62e`, isolated Immich 4.0.1, two generated JPEG
patterns and a generated MP4. No production services or credentials.

- Formatting, Clippy with warnings denied and the locked release build passed.
- Twenty library tests and five session tests passed. Catalog tests compare
  the 103 keys and placeholders in every language against English and check
  regional variants and fallback. Counts use labels to avoid singular and
  plural suffixes. Decimal separators and binary size units use localized text.
- The separate GTK test passed once per language on Broadway. It exercised
  connection, download cancellation, blocked trash, review, undo, restart,
  filter controls and confirmation before reset. Dialog dimensions fit
  980 × 740 at the test display scale.
- In the Russian release interface, entering February 31 produced a localized
  validation message. A minimum of 1 MiB selected only the MP4. Left moved
  it to trash and the summary reported 5,38 МиБ. Ctrl+Z restored it and
  Statistics returned to zero bytes. Immich confirmed the restore by ID.
- Repeated the review against the isolated server in each of the ten
  languages. Used scripted X11 input to skip all three cards and undo once.
  Manually inspected the action row, completion screen and progress in each
  language. All showed three skipped, then two reviewed and one left.
  No clipped controls or missing glyphs were visible at 980 × 740.
- The initial scripted window teardown used XDestroyWindow without a window
  manager, generating X11 BadDrawable warnings on exit. A separate normal
  WM_DELETE_WINDOW check exited successfully twice. After Keep in German,
  reopening in Japanese automatically signed in, showed two items left
  and cleared session undo. All three server assets were outside trash.

These checks cover interface behavior and layout, not native-speaker review
or audible playback. The video used a silent audio track.
