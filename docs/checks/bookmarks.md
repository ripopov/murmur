# Channel bookmarks

On a licensed server, open conversation details and choose **Bookmarks** or press **Ctrl+Alt+B**. The strip stays hidden until the channel has a bookmark. Open an item with a click, right-click it for its actions or use the overflow count to go to the first hidden item.

![Conversation with four shortcuts and five additional bookmarks](channel-bookmarks.png)

In the list, use **N** for a link or **U** for a file. Choose or drop one file. Give the entry a name, optionally choose an emoji or enter a shortcode, and press **Ctrl+S**. You can cancel an upload until the write starts. The server may already have the file if the cancellation arrives after the bytes were sent.

![Creating a file bookmark from a drop](bookmark-file.png)

- Arrow keys select an entry. **Home** and **End** jump to the ends. **Enter** opens the destination and **Ctrl+C** copies the link. File links use the authenticated download endpoint.
- **E** edits the selection. **Delete** asks for confirmation.
- Drag an entry onto another in the list or press **Space**, move with the arrows and press **Space** again. **Esc** cancels a move. **F5** reloads permissions and the list.
- Board links are managed elsewhere. An inaccessible or redacted file has no preview, download or copy action.

![Overflow entry with its destination and available controls](bookmark-overflow.png)

## Verification

Run the following on Linux with the disposable server and CI dependencies.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-bookmarks
```

[Reference versions](../parity/README.md) include Mattermost 12.2.0. The unlicensed Preview server responds with 501 to the bookmarks endpoint. The test substitutes only the license response and bookmark metadata. It uses real users, channel roles, multipart bookmark uploads and file requests. It covers create, emoji selection by shortcode, copy, rename, cancellation and commit of a keyboard reorder, overflow, GTK drop, interrupted upload, retry, preview request and deletion. The core tests also check stale edits, cross-channel records, tombstones, denied access, links with credentials and restricted files.

Full checks against a licensed server, live changes by a second editor and Windows interaction remain outstanding.
