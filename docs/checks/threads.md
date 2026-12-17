# Thread isolation

Mattermost 12.2.0 Preview with collapsed threads always on, local database, no plugins required. Linux, Xvfb 1280×900, GPUI window 1100×760.

Run the shared integration suite from the README and then run the following against the same disposable server.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-thread
```

- The shared local conversation test sends four replies, follows the root, checks counts and membership, fetches pages in both directions and around a post, marks a reply unread, advances to a later reply, reads all and unfollows. The server rejects a membership lookup for an unfollowed thread with 404. Treat that as a missing membership. A thread page needs replies from the server. Using the channel optimization `skipFetchThreads` here returned only the root.
- The GPUI test follows a seeded root, injects a reply from a different user, checks the unread count after displaying the parent and the followed list, then opens the thread. Server reads advance. A live channel post remains unread while the thread advances through a new reply. Shift+Enter inserts a second line. After restarting the client, Enter submits the recovered two-line thread draft. Escape returns to the channel and Enter submits its recovered draft. A separate REST session checks that each message exists exactly once with the expected root.
- Manual Linux checks with the 28-post Design fixture confirmed the reply count link, user portraits, parent Markdown, Follow, Ctrl+Shift+T, an unread badge that updates after a remote reply, a new messages divider and return to the thread draft. The header uses Follow and Unfollow. The official web client also has footer actions.

These checks leave the full official and MatterLeast scenarios open where they require additional UI, another platform, alternate configurations or different timing.

## Thread pane

![The Design channel beside a live thread with a separate unsent reply](thread-dock.png)

Choose a reply count, the message's Reply button or an entry in Threads to open a conversation on the right. Drag the divider to adjust the split. On narrow windows the thread takes the available space. Close it with the × button or press Escape inside the pane. Ctrl-click and middle-click open an independent tab. The tab and dock controls move the live thread between those surfaces.

The link button in the dock controls whether the thread follows the central conversation. With the link enabled, choosing a different channel closes the previous conversation's thread. A pinned central tab stays intact if you choose a thread from another channel. With the link disabled you can read another channel and keep replying in the original thread. Alt+Left and Alt+Right restore the channel and dock together.

`scripts/check-dock` exercises both inputs, formatting, tab promotion, docking, channel switching, Back and Forward, independent navigation and posting against the local Mattermost preview. A loopback observer counts thread requests to verify that moving a thread between surfaces keeps the loaded history. The test checks the channel and root IDs using a separate REST session. `scripts/check-signals` also verifies the thread parent in the outbound typing event. `scripts/check-invalid` covers the independent tab path.

The session model and tests live in `core/src/navigation/panes.rs` and `core/src/navigation/tests.rs`. Each account and view stores its own presentation. A single shared account worker owns REST and WebSocket traffic. GPUI routes asynchronous list, input and read events by the originating composer or request ID.
