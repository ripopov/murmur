# Archived history

Open **Archived** in the [channel browser](discovery.md) and choose **Read**. You can also follow channel and post links, choose **Show in context** in search results or use **Read history** (**Ctrl+H**) from an archived channel’s details. The server decides who can read each page. Reading a public archive does not join the channel or mark messages read.

![Read-only channel with a reply and a reaction](channel-archive.png)

The header shows the archive icon, name and channel type. The banner replaces the composer. The viewer shows posts and replies in chronological order, including when threads are collapsed in live channels. Reaction counts are read-only. Protected posts remain placeholders. Eligible attachments use the regular image and document viewers. Interactive bot actions are hidden.

- Scroll with the wheel, arrow keys, Page Up or Page Down. Home and End move inside the loaded range.
- **Ctrl+Page Up** loads earlier messages. **Ctrl+Page Down** loads later messages after a jump. **Ctrl+End** returns to the latest page. The viewer keeps up to 500 posts.
- Choose **View parent** to follow a reply. A message link highlights its target. The chain icon copies a link to a regular message.
- **Ctrl+I** opens channel details. **Esc** returns to the previous view. **F5** or **Ctrl+R** refreshes or retries after an error.

![Reply highlighted after following a permalink](archived-reply.png)

## Membership

Open **Details** with **Ctrl+I**. A public archive can offer **Join channel** (**Ctrl+J**) when you have permission to join. Existing members can choose **Leave channel** (**Ctrl+L**) unless membership is managed by the server. Leaving a private archive can end your access to its history. Joining keeps the channel read-only. **Esc** cancels the confirmation and **Ctrl+Enter** accepts it.

![Archive membership confirmation](leave-archive.png)

The client rechecks membership, privacy, archive time and permissions when confirming. If another user has restored or changed the channel, reopen the action from the updated details. The server has the final say on membership changes.

## Verification

Run `scripts/isolated-test scripts/check-archive` under Xvfb with Mattermost Preview. The scenario starts in Design with an unsent draft, opens an archived public channel as a nonmember, loads older posts and simulates a revoked permission. The viewer discards the history on error. Retry opens the archive again. The test visits details and an archived reply permalink, checks that reaction and posting requests are absent, and reads back the original draft through the clipboard. It then cancels and confirms both joining and leaving the public archive. The core tests additionally cover leaving a private channel, changed permissions and stale confirmations after restoration.

The core tests also check private history with authorized and unauthorized users on a local server. HTTP fixtures cover out-of-order replies, malformed identifiers, stale channel names, restoration during paging and a 203-post range around a target. The archive uses the live timeline’s reconciliation and bounds, with independent scroll state. It has no draft slot or persistent post cache.

Remaining comparisons include the official client’s archived sidebar entries, desktop assistive technology and Windows interaction.
