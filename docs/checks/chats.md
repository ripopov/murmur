# Direct and group messages

Click **+** beside Direct messages, choose **New chat** in the sidebar picker or press **Ctrl+N**. Mattermost's **Ctrl+Shift+K** also opens this picker unless the composer has selected text. In that case the selection becomes a link label. **Ctrl+Alt+K** always opens the link form in the composer.

## Find people

**Chats** (**Alt+1**) starts with recent conversations. Switch to **People** (**Alt+2**) for the paged user directory. **Ctrl+F** focuses the search field. Search by name, username or email. The server controls which accounts and fields are visible. A search returns up to 100 people. Clear it to recover the previous directory pages. Deactivated users can appear in existing conversations.

Click a row or use the arrow and page keys to highlight it. Click an avatar or press **Ctrl+P** for a profile. **Esc** returns to the list. Double click, use **Add** or press **Enter** in search to select a person. Choose **Add all** on a group to select its other members. The app checks membership IDs and the server's canonical group identifier before adding anyone.

## Choose a conversation

The text filter and selected participants work independently. Search for another person without removing those already selected. Groups must include everyone you selected and match any search text. In Chats, clearing search shows existing conversations with everyone you selected.

![A group containing one more person than requested](chat-picker.png)

Use the × beside a participant to remove them or press **Backspace** with an empty search to remove the last person. **Clear** removes everyone. Choose one to seven other people. Adding someone beyond the limit disables submission until the selection fits.

**Ctrl+Enter** activates the primary button. **Open chat** switches to an existing direct message or exact group. **New conversation** submits the selected IDs to Mattermost. The server may return a matching group that already exists. A group with extra members remains a suggestion. The app never sends a message during selection.

![All three other participants match](chat-group.png)

A failed page or roster lookup can be retried with **Ctrl+R**. A rejected creation keeps the selected people and needs another explicit submission. Closing or changing teams retires pending results.

## Verification

Run `scripts/isolated-test scripts/check-chats` on an isolated Linux display with Mattermost Preview. The test observes the login, roster, profile, search, history and creation requests through a local relay. It rejects the first directory read and first creation request, then checks the exact IDs on retry. It verifies both the existing four-person group and a new three-person conversation. The shared core tests cover reordered identities, incomplete and stale results, page boundaries, limited concurrent requests, overflow, cancellation and authorization errors.

Interactive Windows and screen-reader checks remain open.
