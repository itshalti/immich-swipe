# Immich Swipe 0.1.0-beta.1 verification

Tested release code at `15500b2` on x86-64 Linux, GTK 4.24.2 and GStreamer 1.28.10. The isolated test deployment used Immich v4.0.1, PostgreSQL 19 with VectorChord and Valkey 9. Its only network interface was loopback. Test media consisted of a generated colour chart and a seven-second animated test pattern with a silent audio track. No personal media or production credentials were used for this release check.

## Manual release checks

The reviewer interacted with the GTK window on a virtual X display, inspected captured window frames and queried the isolated server for the state of both test assets.

| Check | Observed result |
| --- | --- |
| Unreachable endpoint and invalid test key | Connection and permission messages appeared separately. A valid key then connected. |
| Empty library | The review ended without enabling Keep or Trash. |
| Relaunch with isolated Secret Service | The saved session reopened without typing a key. The undo stack started empty. |
| Random photo and video | Both appeared once per pass. The first item varied between runs. |
| Play, pause, M and timeline drag | The playhead moved, paused and sought without changing items. M changed the mute indicator. Audible output was not evaluated. |
| End of playback and Space | The video held frame 167 at 6.958 seconds. Space restarted playback. |
| Trash disabled after connection | Left arrow left both items unchanged, disabled Trash and offered Retry. Re-enabling trash and retrying restored the control. |
| Drag left on the video, drag right on the photo | Only the video was trashed. The selection ended. |
| Undo twice | The photo returned locally, then the video returned from trash. The API confirmed both items were outside trash. |
| Fresh clone in an isolated build environment | Built with Cargo release mode using a clean home and target, host Linux toolchain and cached dependency archives. Clicked Keep on the photo and Trash on the video. Ctrl+Z restored the video. Both server states were verified. |

## Other checks

All 15 release tests passed, including the GTK test with a separate generated video. Formatting and Clippy passed. Simulated responses covered permission failures, interrupted transfers, uncertain deletion, unsuccessful restoration, disabled trash and malformed feature responses.

A separate API experiment changed the server trash setting between the check and the request. Immich 4.0.1 initially marked the synthetic file as trashed with `force: false`. The setting was immediately restored and the file recovered. This does **not** guarantee recovery after the server's cleanup job. Keep trash enabled throughout review.
