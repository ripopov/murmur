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
