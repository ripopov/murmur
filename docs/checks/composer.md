# Composer regression checks

The [local server](../parity/README.md) returned a limit of 262,144 characters. These checks use the same isolated Xvfb setup as [thread recovery](threads.md).

- Open Design with a synthetic reader. Select two words, Ctrl+B, Ctrl+Up, Ctrl+Shift+P. The [preview](compose.png) shows bold text, a Unicode wave and a line break while the editor keeps the source. A previous Rust code block has highlighting and a copy control.
- Select the Enter control in the toolbar. Enter and Shift+Enter now insert new lines. Ctrl+Enter sends. The independent REST client retrieved the exact three lines with the bold markers intact.
- Press Ctrl+Alt+K to insert a link. With a label selected, Ctrl+Shift+K also opens the link form. The link form takes the selected text and puts focus in the address field.
- Run `scripts/check-thread` on a private X display. In addition to the two-draft restart test, it relaunches again and presses Enter. The test verifies that the consumed draft was not sent twice. It then selects text, formats it using Ctrl+B, opens the toolbar and preview, inserts a second line, sends and checks the raw Markdown on the server.
- Run `cargo test --workspace --all-features` for Unicode boundaries, prefixing selected lines, toggling markers and selection, links, quoting and alias handling. The shared storage test also exercises a retry after starting a new reply.

These checks do not cover every keyboard layout, IME or hardware device.

## Formatting and links

Select text in a draft or an edit. Ctrl+B and Ctrl+I toggle independently, including when both styles are active. Ctrl+Alt+C and Ctrl+Shift+C choose code delimiters that can contain the selected backticks. A fenced block starts on its own line. List controls recognize indented items and multi-digit numbers and can switch between ordered and unordered lists.

Ctrl+K on selected text or within an existing Markdown link opens the link editor. With no link or selection, Ctrl+K still goes to channel navigation. Ctrl+Alt+K always opens the form. It selects the current address for replacement. Use a full HTTP or HTTPS address without embedded credentials. Leaving the label empty shows the address. Escape keeps the source intact.

`scripts/check-formatting` on Linux verifies all five inline and code shortcuts, ordinary Copy while the contents remain selected, one-step Undo, both emphasis styles on the same word, multiline code, brackets in labels and editing a link at the caret. It also checks a post revision while a separate draft stays in the composer. The checks read the clipboard and fetch the resulting Markdown from Mattermost. The tests in `core/src/markup` run on both desktops.

### Paste

Ctrl+V, Shift+Insert or **Paste with formatting** converts supported clipboard HTML to editable Markdown. Ctrl+Shift+V and **Paste as plain text** take the text version. Open formatting with Ctrl+Up to find both buttons. Paste a URL on a selected label to create a link. Paste several lines within a quote to repeat its prefix. Plain paste bypasses both transformations. Code spans and fenced source keep literal text.

The converter uses [htmd](https://crates.io/crates/htmd) (Apache-2.0) with Mattermost rules for links, tables, mentions, wrapped code lines and strikeout. It reads no remote resources. HTML above 1 MiB or nested beyond 64 elements falls back to plain text. Rich clipboard images represented only by HTML use their descriptions. A native bitmap or a file-manager selection can still stage attachments in a draft. Text exceeding the server limit becomes a text attachment when uploads are allowed. A revision cannot acquire new attachments through paste.

- `scripts/check-rich-paste` offers text and HTML together under X11. It verifies the exact table and raw TSV including the final newline on a headerless table, Undo, paste on escaped link labels, nested quotes, code, replacement, editing in the middle of a post, thread routing and a delayed clipboard response after new typing.
- `scripts/check-desktop-chat` uses the real buttons with a Unicode table and checks the outgoing body on a loopback server on Linux and Windows. The Windows fixture publishes CF_HTML with UTF-8 byte offsets and CF_UNICODETEXT. The X11 fixture publishes text/html and UTF8_STRING.
- `scripts/check-file-list` and `scripts/check-paste` exercise native files, an image, encrypted recovery, long text and exact bytes received by Mattermost.

### Send shortcut

Open formatting with Ctrl+Up. The button next to the pin cycles through **Enter**, **Ctrl+Enter** and **Code blocks**. The account keeps its previous choice across upgrades. In Code blocks mode, Enter adds a line inside fenced code and sends ordinary prose. Ctrl+Enter sends from inside the block and adds a matching closing fence if there is code and the closer is missing. In Enter mode, Ctrl+Enter inserts a line. Shift+Enter always inserts a line.

The same account choice applies to drafts, revisions and thread windows. `scripts/check-formatting` sends a two-line post in Ctrl+Enter mode, switches to Code blocks, sends prose, closes an unfinished Rust example, revises it with a longer fence containing literal backticks, and checks an already closed block. The core tests also cover legacy accounts, tilde fences and caret position.

## Completion and commands

Run `scripts/check-compose` under the same Xvfb setup. The test types a partial username, channel and emoji and accepts suggestions with Tab and Enter, including moving the highlight down and back up. It checks the exact combined message on the server. It runs the server's shrug command, attempts an unknown command and recovers the draft by prepending text. No raw invocation should appear as a post. It also checks the final Markdown of a link inserted using the link dialog. Reproduced locally on Linux. Core fixtures cover changes to a draft during an invocation and the GUI unit tests discard stale results from a different query.

Run `scripts/check-command-latency` to delay an accepted invocation, reject a second and reject a third after typing has resumed. Submission clears the editor immediately. A rejection restores the text automatically when the draft is empty. If a newer draft exists, [the older command](command-recovery.png) stays in the encrypted workspace with Restore, Copy and Discard controls. The test sends the newer draft unchanged and restores the older command for review.

`scripts/check-invalid` tests [unknown commands in a reply](unknown-command.png) and the main channel. Only a specific command-not-found response offers “Send as message” or a second send keystroke. Edits and navigation clear that offer. The test retypes the last character, checks that the next send still invokes the command and verifies the parent ID and exact text of every confirmed post. It repeats permission and unrelated routing failures and checks that neither publishes the argument.

### Names and groups

Type @ and a username, first name, last name or nickname. The editor accepts both @ and ＠. A [full name](member-completion.png) can narrow the list of known members. Murmur keeps at most one page of 40 active members per open composer for two minutes and suggests up to 25 from that page. It also queries Mattermost by prefix. Only the local list matches text after a space. Guests, bots and people outside the conversation are identified in the list. Use ~ to complete a joined channel or search for a different one.

When allowed by the server, suggestions include @here, @all, @channel and [group mentions](group-mentions.png). The editor resolves permissions from assigned roles and filters archived and non-referenceable groups. A constrained team or channel uses its own directory associations. Use the wheel or arrow keys to move through suggestions. Page Up and Page Down move five entries. Click, Tab or Enter completes a token. Escape dismisses the menu.

`scripts/check-completion` exercises real users, roles and posts on Preview with synthetic licensed group results. It disables the user autocomplete endpoint to force the local path, checks wheel and keyboard selection, and delays a response across a change of prefix. `scripts/check-compose` also tests a working user endpoint. The core tests cover constrained groups, member bounds, missing permissions, direct and group conversations and invalid responses. Verification on a licensed directory and the complete guest permission matrix remains open.

## Emoji

`scripts/index-emoji /path/to/mattermost` reads the [pinned web client](../parity/README.md) and indexes the server's Unicode sequences, categories and identifiers. The 3,300 entries include skin variants and aliases. The index omits artwork and the non-Unicode Mattermost logo. Some Linux installations mix color and monochrome glyphs depending on font fallback.

- Run `scripts/check-compose` to replace a selected word using Ctrl+Shift+E, search for “rolling floor”, verify the stored shortcode, hover the most recent incoming message and add a rocket reaction. The script checks the exact target through the reactions API.
- On the ARM64 emulator, hold the first picker item. [The choice of skin tones](emoji-android.png) appears above the grid. `scripts/android-smoke` selects medium, sends and verifies exactly one message with the corresponding wire name. This catches accidental default selection on touch release.
- The core tests cover the supported tone and gender identifiers and the ranking model. Picker tests check alias priority and variant deduplication.

## GIFs

Open **Emoji** with Ctrl+Shift+E and choose **GIFs** (Alt+G), or go straight there with Ctrl+Alt+G. An empty field shows trending GIFs. Search for up to 50 characters. Down and Up move by rows. Alt+Left and Alt+Right select adjacent results while there is text in the field. Page Down and Page Up load more or previous results. F5 retries a failed request. Alt+E returns to emoji. Escape closes the picker.

Click a tile or press Enter to replace the selection with one editable Markdown image. You can undo it, type a caption or send later. Replies use the thread draft. The reaction picker has no GIF tab. The tab requires the server's emoji picker, GIF picker and GIPHY key. A live settings change closes an unavailable tab.

Opening the GIF tab contacts [GIPHY](https://developers.giphy.com/docs/api/) directly. Only the GIF search field supplies search terms. The client requests G-rated results in provider order, uses the configured key for search and trending, and never sends the Mattermost session to GIPHY. Media requests carry no API key. The current result page lives in memory until you change pages or close it. Choosing a result loads its image and puts the provider's media URL in the draft. An unsolicited external image still needs your consent. Animated previews respect reduced motion. A still frame replaces GIFs that exceed the animation budget.

- `scripts/check-gifs` runs the native app against Mattermost Preview with a loopback provider. It verifies both animated frames, confidentiality of the emoji search, empty results, rate-limit recovery, a late search, paging, single-step Undo and Redo, the sent channel message, mouse insertion in a reply and the untouched parent draft. The fixture checks HTTP headers and parameters.
- `scripts/check-desktop-chat` checks the same picker in the Linux and Windows clients. The test clicks the first search result and verifies the exact captioned post, both frame colors and a server change that disables the provider while the picker is open.
- A separate Linux run used the actual client configuration of Preview 12.2, searched for `hello` and sent the first result to an isolated local channel. The posted Markdown retained the selected media URL and the image animated. No provider key or live result is bundled with the tests.

## Custom emoji

[Linux server picker and message](emoji-custom.png) shows an authenticated server icon next to a text run, its literal name inside code, and a reaction chip for that icon. A second PNG was added with the portal chooser. The server returned both names. Selecting Remove and the second icon presented its name and server-wide scope. Confirming removed only the second name.

`scripts/check-compose` registers a unique custom icon on the fly, searches in uppercase and checks the lowercase alias of the resulting message. The core integration test covers the multipart upload, duplicate rejection, list, search, retrieval and deletion. The renderer accepts only account-local images resolved through the emoji API. The cache keeps up to 160 custom images per account in memory. Loading a new identifier with an existing name discards the old image. Calls to the emoji endpoints require a server that enables custom emoji and allows the test account to create them.

## Revisions and reactions

Run `scripts/check-actions` under Xvfb. A second session changes the post during a multiline edit. The [conflict controls](edits.png) show the newer content. Keeping the local text leaves the newer server post intact until Save. Sending the separate draft then creates its own post. A fresh GET before the patch compares the text and file IDs. A simultaneous update between the GET and the write can still race.

Another author posts to the channel. The test uses the keyboard picker and typed reaction expressions on that post. Up targets the reader's own message, clearing the editor and repeatedly pressing Enter requires explicit confirmation, Cancel leaves the post in place, and Delete removes it. Shift+Up puts a reply under the other author's message. The core integration test also uploads a file, adds and removes a caption without losing the attachment, then detaches the file and keeps the new text.

## Quote recovery

On Linux, run `scripts/check-quotes` under Xvfb. It quotes a short message from Alex Hart, restarts the process and sends the recovered draft. It verifies the redirect, excerpt, body and MatterLeast post property through REST, then edits the answer and checks all four again. Finally, it drags over part of the rendered answer, inserts that selection after an existing draft, adds text and verifies the exact attribution and line boundaries. Clicking the author link of a partial quote reopened and highlighted the [original](quote.png) in the seeded Design channel.

The five shared formatting tests in `core/src/quote.rs` reproduce the five cases in `tests/QuotedReplyFormatTest.cpp` against the platform-independent code. A mismatching property leaves the original message intact. Mobile text selection and accessibility still need device checks.

## Forwarding

With the Site URL set as in the README, run `scripts/check-forward` under Xvfb. It cancels with Escape, sends a comment and canonical link from Design to Engineering, checks the server-provided embed, forwards a standalone copy and checks its attribution. It then sends the independent source draft. [The destination](forward.png) includes two authorized previews. The same script on a server with an empty Site URL exercises the standalone path only.

Core tests also create a direct conversation when forwarding to a new recipient, reject forwarding that direct message elsewhere, and reject a text copy of a changed post or a post with attachments. The seven cases in PostForwardPolicyTest have corresponding checks in `core/src/forward.rs` and `core/src/permalink.rs`. Private preview snapshots are omitted from persisted history. A withheld embed leaves the original link visible.

## Priority and reminders

On Linux under Xvfb, `scripts/check-priority` changes channels with an Important draft, sends it on return, and checks through REST that the next message is Standard. It sends an [Urgent post](priority.png), recovers from a past reminder time, submits a future time and types into the restored composer. The local Preview server sent a [System DM](reminder.png) for a near-term reminder with a preview of the source post in Design. The server confirms a request immediately with a private event. Delivery can lag behind the requested time.

The unlicensed server accepts priority and reminders and rejects acknowledgement requests and persistent notifications. The client hides those options. Core tests cover repeated and skipped local times, acknowledgement replay, licensing, payloads and a rejected undo against a synthetic HTTP server. A licensed installation, mobile interactions and desktop screen reader behavior still need verification.

## Two sessions editing drafts

On Linux under Xvfb, run `scripts/check-drafts`. It loads a reply created through an independent session, checks unread state while the list is open, resumes the exact thread, posts and checks that the server draft is gone. It then overlaps a composer edit with a second session's update and verifies that Enter does not publish either version until the user resolves the [conflict](drafts.png). The test covers disabling sync, local editing, re-enabling, confirming a discard, incoming WebSocket changes, and sending both a channel draft and a reply from the list.

The shared core compares the latest list with the last acknowledged content before writing. Simultaneous changes after that fetch can still race because the API lacks a conditional write. Drafts with unsupported plugin properties stay on the server. A local file attachment keeps its draft local until the file is removed or posted. Sync is scoped to the current team's conversations and direct messages. Switching back or reconnecting fetches the latest list.

The API 35 emulator test disables server draft sync before sign-in. It sends a draft recovered after process death from the Android Keystore protected workspace. This rules out restoring the text from another session on that test.

## Scheduled posts

The Linux test `scripts/check-scheduled` uses real login, WebSocket, draft and post APIs on a disposable Mattermost Preview server. A loopback service supplies just the licensed settings and an in-memory scheduled-post API. No installation settings are changed. The test rejects an elapsed time, creates a [weekly schedule](schedule-form.png) in Europe/Paris, opens the [team list](scheduled.png), changes the content, time and repeat option, and checks delivery and cancellation separately. Core tests include stale edits, ambiguous or partial send failures, duplicate requests and local clock transitions.

A licensed server, delivery by its scheduler, and recurrence across an actual time change remain unverified. The editor supports text and compatible properties. Existing entries containing unsupported metadata stay on the server and have restricted controls. Free servers keep the ordinary composer.

## Server acceptance

In bubble layout, your outgoing post has a spinner while Murmur sends it. A single check means **Accepted by server**. Hover over the check for that label. A warning triangle marks unconfirmed delivery. In classic layout, a pending message has a dimmed body and a sending label. Both layouts keep the message available for retry or recovery to a draft if delivery fails. When the result is uncertain, check the conversation before retrying. Recipient read status from plugins is deferred.

![One confirmed post with the acceptance tooltip](delivery.png)

The pending queue and visible timeline match the temporary identifier, author, channel and thread together. A server confirmation takes precedence over a later HTTP error. The encrypted cache records whether the author was a webhook without retaining its action data. Preexisting cached rows wait for refreshed server metadata before showing acceptance.

On Linux, `scripts/check-delivery` holds one request, verifies the animation, submits the post to local Mattermost and waits for a WebSocket confirmation. It checks that the bubble stays in place, returns an HTTP 504, then rejects a second message and checks the warning and server history. Both default and single-core DejaVu runs passed. `scripts/check-transfers` covers cancellation, recovery and reuse of uploaded files. The Rust tests include cross-thread and cross-author collisions, deleted messages, webhook forms and late failures.
