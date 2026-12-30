# Light and dark themes

Manual checks used the Linux release binary (SHA-256
`cf6040a87989484b2c69c1caf2c83130e9d4430ab7bbee790e3e3af2631a76af`)
on a virtual X11 display with an isolated home, keyring and loopback-only
Immich 4.0.1. The library contained two generated JPEGs and one generated MP4.

- Switched themes on sign-in. Both palettes showed legible field hints.
  An unused port produced a connection warning. The test account signed in successfully.
- Opened filters in light mode. Switched to dark during review and confirmed the same image and count.
- Disabled server trash and pressed Left. The warning appeared and all three items stayed active.
  Re-enabled trash, retried and pressed Left. The server marked the image as trashed.
  Switched themes and pressed Ctrl+Z. The server confirmed restoration and statistics returned to zero.
- Kept one image, switched themes and checked statistics. Restarted in light mode.
  Two items remained and all-time kept stayed at one, with a new session count of zero.
  Switched to dark on the video card and checked statistics again.

GTK logged two focus-out warnings during sign-in under Xvfb. Both sign-in attempts
returned the expected result. The automated GTK checks passed in all ten languages,
including theme persistence and an unwritable preference path.
