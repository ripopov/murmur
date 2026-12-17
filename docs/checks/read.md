# Channel read tracking

December 17, 2026 on Linux Xvfb with [the local Preview server](../parity/README.md).

* `scripts/check-read` created three accounts, a team and a conversation. After a baseline read, two more posts arrived. The first spanned 38 paragraphs. The client opened on the unread line, leaving the server count at two. Scrolling to the end cleared the count. While xmessage owned the focus, another message arrived. The count stayed at one until reactivation and then cleared. The test passed twice, including after enabling live membership updates.
* `core/src/read.rs` tests partial checkpoints, stale confirmations, concurrent newer messages, optimistic post exclusion, visible and hidden manual markers, exit, retained high water, replacement and re-entry. `local_conversation` uses real read, unread and history endpoints. The check for a stale full read deliberately sends an older observed post while newer posts are already on the server. It verifies rejection before attempting the current tail.
* `src/history.rs` tests clipping on both edges. A seeded desktop run with an end-aligned GPUI list exposed an empty index range. Recording clipped row bottoms during paint fixed this and the server then reported zero unread instead of three.

This check covers channel posts. It does not verify thread markers, optional read receipt plugins, animations, Windows focus or Android background transitions.
