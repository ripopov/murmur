# Sidebar checks

Linux Xvfb desktop at 1100×760, the API 35 ARM64 test APK, and the [local Preview setup](../parity/README.md), December 17, 2026.

* `core/src/sidebar.rs` tests the category order independent of the order of returned objects, alphabetical, manual and recent sorting, collapsed categories retaining active and unread conversations, search inside a collapse, muted badges and fallback groups. The integration test creates a category, renames, moves and sorts a regular channel and DM inside it, collapses and mutes it, checks the server-side membership, unsets mute, moves chats back and deletes the category. It also checks that a built-in category cannot be deleted.
* In the seeded desktop client a category created in another session appeared over WebSocket. A 26-letter name in Create showed −4 and disabled submission. Four backspaces re-enabled creation. Moved Design into that 22-letter category. Mute reduced Unread from five to four and displayed the muted symbol on Design. Unmute restored five. Confirmed deletion moved Design back to Channels. Light and dark themes rendered. Ctrl+K then Research and Enter from a new login selected Research.
* The Linux smoke test uses Ctrl+K to select town-square, types a draft, restarts and verifies the message's exact destination via REST. It adds another account from Settings and checks that drafts remain separate on the second restart. Android smoke taps the first channel, restores a draft after force-stop, sends, verifies server state and checks a background notification. Tested the embedded Lucide icons on Android with the desktop source tree unavailable.

Pending checks include Windows interaction, drag and drop, managed categories, operator-driven server changes and keyboard traversal across every selector. The Android emulator is not a physical device.

## Closing direct and group conversations

Choose **Close conversation** from the channel details or the sidebar context menu. **Ctrl+Alt+H** closes the current DM or group chat, as does **/leave** from the main composer. Personal notes are separate. A confirmed close redirects the active conversation to Town Square where available. Closing from another row leaves your current chat in place.

![Town Square after closing a DM with a draft](closed-direct.png)

Use **Ctrl+K** and a name, username or visible email address to reopen a DM. Search also reaches older conversations beyond the history limit. A new post resurfaces a closed conversation, including one received while the close request is in flight. Unread and favorite conversations have priority over the limit. The direct message category menu allows 10, 15, 20 or 40 recent conversations.

![Direct message history preferences](direct-limit.png)

The Linux X11 test `scripts/check-direct` uses real Mattermost preferences and posts. A loopback proxy rejects the first hide and pauses a later one while a second user posts. It verifies the redirect, destination of the restored draft, history limit, direct and group preference keys and continued membership. Core tests in `direct.rs` check preference deletion, limits, replay, account boundaries and the newer activity winning over an earlier hide. The combined sidebar regression test uses the same DM ID in two accounts.

![A reply arrived while the close request was pending](direct-activity.png)
