# Murmur

**[Download Murmur 0.1.2](https://github.com/ripopov/murmur/releases/tag/v0.1.2)** for Windows x64 (ZIP) or Linux x86-64 (AppImage or tarball). No installer is needed. See the [portable guide](docs/checks/portable.md) for checksums, first launch and updates.

**Certificate trust** in 0.1.2 includes the Russian Trusted Root CA and two Russian Trusted Sub CA certificates by default, as in MatterLeast. These certificates apply to all hostnames within Murmur. See [trust scope, fingerprints and build options](docs/checks/transport.md#certificate-trust).

[![Murmur with a channel and thread side by side](docs/checks/workspace.png)](docs/checks/workspace.md)

Early Rust Mattermost client for Linux and Windows. See the [remaining feature inventory](docs/parity/remaining.md). [Parity tracking](PARITY.md) records remaining work against MatterLeast a6ca36e7 and the [official Mattermost clients](docs/parity/README.md). Do not migrate a working profile yet.

Run `cargo run --locked` with rustup on Linux. See [.github/workflows/check.yml](.github/workflows/check.yml) for Linux dependencies and the Windows build job. Kit 1.0 reexports GPUI 0.3.0. Check with `cargo tree -i gpui`. The workspace pins stable Rust 1.100.1.

Use HTTPS. Legacy HTTP servers require a separate confirmation at each connection outside localhost. Enter the server address and press Tab or Enter to discover sign-in methods. Enter your login and password, choose Access token, or use a provider offered by your server. When prompted, enter your current authentication code. See [account access and recovery](docs/checks/signin.md). Select a team and channel. Enter sends text and Reply opens a separate thread. Refresh rebuilds the visible history from the server. An encrypted reading position restores the last post and offset when available. The encrypted workspace caches up to 100 messages from four recent channels where secure storage is available. Sign out removes the local login and requests server logout for sessions created by Murmur. User-supplied tokens stay valid. Add account opens an independent tab. Select the account at the top to switch. Saved HTTPS sessions reconnect on startup unless disconnected. Under **Options** you can give the server a display name or turn off **Remember sign-in** for a new account. Drafts and last selection use encrypted snapshots keyed by server and user. A locked or unavailable OS vault may prevent persistence. Keep a separate copy of important text. Interrupted sends in encrypted snapshots return as retryable. Check the server before retrying an ambiguous send.

Use the paperclip or Ctrl+U, drop files in a conversation, or paste an image or file selection into the composer. Long pastes over the server post limit become text attachments. Select a queued filename to remove it. Local files are reopened at send time. See [attachment checks](docs/checks/files.md). Preview small text files inline or select a picture to open the [gallery](docs/checks/files.md#image-gallery). The gallery supports JPEG, PNG, GIF, WebP, BMP and TIFF. Desktop Save as requires a new filename. Ctrl+J opens Transfers. Cancel is available until the final confirmation step. Retry a failed upload from the post or move it back to an empty draft.

## Verification

Run the three checks from goal.md. For integration use an empty disposable server bound only to localhost. If the Preview server reaches the activated user limit, start a fresh disposable instance. Set `MURMUR_TEST_PORT` to its loopback port for the integration and smoke scripts. The default is 18065. The tests create accounts and teams. Requires Linux, Docker, Secret Service, Python requests, Xvfb, xdotool and cargo-llvm-cov with llvm-tools-preview.

```sh
docker run --rm -d --name murmur-local -e MM_SERVICESETTINGS_SITEURL=http://127.0.0.1:18065 -e MM_TEAMSETTINGS_ENABLEOPENSERVER=true -p 127.0.0.1:18065:8065 mattermost/mattermost-preview@sha256:f98cb0a49e0173f83dc581762a73158d14f29328cf1064dfe2434bc9f5ed6050
curl --retry 30 --retry-all-errors --retry-delay 2 -fsS localhost:18065/api/v4/system/ping
scripts/isolated-test cargo llvm-cov -p murmur-core --summary-only --fail-under-lines 95 -- --include-ignored
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/smoke
docker stop murmur-local
```

Coverage measures all core source files including inline tests. The GUI is a separate binary exercised by the smoke script. The isolated test starts an ephemeral Secret Service. The smoke test restarts Murmur with an unsent draft and verifies one server post after Enter.

## Baseline and compatibility

[Matched Linux measurements](docs/benchmarks/README.md) include startup, memory, scroll response and network interruption tests against MatterLeast a6ca36e7. The initial Murmur build misses the default startup and RSS targets.

## Archived Android prototype

Android is deferred. This section preserves the earlier prototype instructions and test results. Current commits target Linux and Windows and may require updates to the mobile backend.

On Linux install Java 21, zip, Android platform 35, build tools 35.0.0, NDK r28c, then set ANDROID_HOME and ANDROID_NDK_HOME. Install the Rust target with `rustup target add aarch64-linux-android` and run `scripts/android`. The output is `target/apk-arm64-v8a/murmur.apk` signed with a local debug key. Do not distribute as a release.

The script fetches Longbridge's GPUI mobile backend at 7548ebc4b24f00494af9976af8852c7163ded9ce under Apache-2.0 and applies android/platform.patch. Murmur adapts surface setup, atlas operations, main thread dispatch, hardware key commits and keyboard insets to GPUI 0.3.0. JNI and NativeActivity bindings live in the platform dependency. The sole local exported native entry point is in android/src/lib.rs. Bundled DejaVu Sans covers GPUI fallback families absent from Android. See android/assets/licenses.

With the disposable server above and a dedicated API 35 emulator (1080×2200, 420 dpi, English Gboard, lavapipe, ARM64 translation), set ANDROID_SERIAL and run `scripts/android-smoke`. It builds and clears only a separate io.github.ripopov.murmur.smoke test app, grants notification permission, launches the ARM64 APK, types through the keyboard bridge, force-stops and relaunches the process, opens the conversation with its recovered draft, taps Send, checks the server, backgrounds the client, sends a DM, verifies a notification and resumes. Tested on Linux with the translated ARM64 build. SwiftShader crashed in the emulator Vulkan driver. Physical ARM64 remains unverified. Windows launch is checked in CI.

Android Keystore protects session tokens and per-account draft keys with AES-GCM. Encrypted workspaces live in private app storage. Mobile limitations include generic background notifications only while the process and WebSocket survive, no per-channel notification rules or notification deep links, and incomplete IME and accessibility support. Use synthetic data for testing.

## Conversation controls

Use Find or Enter to search. Queries lets you choose a team or all teams, name the current search and save it. Run a saved search by name. Saving the same terms and scope under a new name renames the entry. Pending changes are encrypted with your workspace and synced through Mattermost preferences. Use Sync to retry. Saved lists flagged posts. Pins lists pinned messages in the active channel. Open the ••• menu on a confirmed message for thread history, quoting, pinning, saving, three quick reactions and editing or deleting your own posts. Delete needs a second click. Show in context opens the selected post with surrounding messages. Load earlier and Load newer move the 500-row window in either direction. Jump to latest rejoins live history. Use Load more under saved messages, mentions and search results. The server may cap database searches. Switching away closes the editor. Theme selection is stored in the account workspace.

Under +, use the sidebar text field with Channels or People to search. Select several people for group chat. Create public or private channels by entering a name and choosing the visibility. The panel includes favorite, mute and explicit read actions. Channel discovery currently returns one page. Mute updates server preferences and the unread filter. The generic Android notification bridge does not yet filter by mute.

## Members and status

Click your identity at the bottom of the sidebar or a message author's avatar. Use Edit profile for your name, nickname and position. Change photo accepts a local file supported by the server. Click the availability control for your current status, including a timed Do not disturb. Choose Set a custom status for presets, recent statuses, a searchable emoji name and a local expiry. Clear or save with both fields empty to remove a status. Recent statuses are shared with other clients on the account. Open someone's profile to copy their username or send them a direct message. Profile photos are held in memory.

## Navigation

Click the team name to switch. Use + for discovery and account settings at the bottom of the sidebar for the theme, adding an account and signing out. Open Personal (Ctrl+Shift+Y) for your self-chat. Saved (Ctrl+Shift+S), Drafts (Ctrl+Shift+D) and Mentions (Ctrl+Shift+M) stay available in unread mode. [Collection behavior and tests](docs/checks/collections.md) cover navigation and read tracking. Click Unread to filter and use the folder button to create a category. Click a heading to collapse it. The category menu controls sorting, manual order, and moving the current chat. Custom categories support renaming, mute and confirmed deletion.

Ctrl+K focuses conversation search. Enter opens the first match. Alt+Up or Alt+Down changes conversation. Add Shift for unread only. Ctrl+Shift+U toggles the unread filter. Ctrl+F focuses message search. Escape dismisses the active menu or search.

## Reading

Opening an unread channel requests a page around the unread boundary unless there is a saved position. New messages marks the first unread post on entry. With the window active, Murmur checks the bottom edge of each drawn post. It checkpoints partial progress at the next post and acknowledges the channel when the visible post reaches the server's latest message. Mark unread in the message menu rewinds that point. A marked post that was visible must leave the viewport and return before it counts again. Use Refresh to retry a failed checkpoint.

On Xvfb with x11-utils installed, run `scripts/isolated-test scripts/check-read` at 1280×900. It checks actual server counts with a long post, a scroll to the end and loss and recovery of window focus. See [the read tests](docs/checks/read.md).

## Threads

Use Reply or a reply count to open a thread. Your channel draft and attachments stay separate. Use the back arrow or Escape to return. The link next to the original message shows it in the channel. A restored workspace reopens your last thread. When the server enables collapsed threads, follow or unfollow from the thread header. The overlapping messages button or Ctrl+Shift+T opens followed threads. Filter to Unread or mark all followed threads read. [Thread tests](docs/checks/threads.md) cover the wire protocol and independent draft recovery.

## Conversation layout

Switch [classic](docs/checks/classic.png) and [bubble](docs/checks/bubble.png) layouts from the title bar. The choice is saved per account. Desktop starts in classic mode with short runs by the same author grouped within five minutes. Android starts with bubbles. Select a reaction count to add or remove your own reaction. By default Enter sends and Shift+Enter or Ctrl+Enter inserts a line break. The composer grows to six lines.

Use Ctrl+Shift+J to [switch, join or create teams](docs/checks/teams.md). Choose Alt+1 to search, Alt+2 to review an invitation, or Alt+3 to create a team.

Use Ctrl+Shift+I for [channel details and members](docs/checks/manage.md) or Ctrl+Alt+I for team settings and archived channels. Ctrl+S saves changes. F5 reloads server values. Select the member count in the title bar to find or invite people.

Select the conversation title to see the purpose and header, change favorite or mute settings, mark the channel read, or open a direct message profile. Search, pins and layout controls are also in the title bar. F5 reloads the open conversation or collection.

## Formatting

Use the T button or Ctrl+Up to open the formatting toolbar, and Ctrl+Down to hide it. Pin it to keep it open after sending. Choose Enter or Ctrl+Enter in the toolbar to change the send shortcut. Shift+Enter always inserts a line break. The toolbar also includes headings, bulleted and numbered lists and quotes. Ctrl+B toggles bold, Ctrl+I italic, Ctrl+Shift+X strikethrough, Ctrl+Alt+C inline code and Ctrl+Shift+C a code block. Select a label and use Ctrl+Shift+K to insert a link, or paste an HTTP or HTTPS address over it. Ctrl+Shift+P toggles a [live preview](docs/checks/compose.png).

The composer checks the server's maximum message length in Unicode code points before sending, with a fallback of 16,383. Markdown is kept in drafts and sent in its original form. The display and preview preserve hard line breaks, substitute built-in emoji aliases outside code, and include syntax highlighting and copy buttons for code blocks.

## Suggestions and commands

Type @ for a person, ~ for a channel or a colon and at least two letters for emoji. Start a message with / to list matching server commands. Use the arrow keys to select, Tab or Enter to accept, or Escape to close. Click or tap a suggestion to insert it. A complete slash command runs on Enter with the usual send shortcut. Remove pending files first. A failed command keeps its text. If the server reports an unknown command, use Send as message or repeat the send shortcut to publish it as text. Editing cancels confirmation. Private responses are shown above the composer. Links returned by commands require a click.

## Emoji and reactions

Click the face by Send or press Ctrl+Shift+E. Search for words in order, browse categories, or use Page Up and Page Down. Alt+Left and Alt+Right move horizontally during search. Enter chooses the highlight. Escape returns to the composer. Change skin tone with the wave and gender with the person button. Hold a supported emoji to override its tone once. Defaults and reaction history are stored per account.

Hover over a post and click the grinning face to add or remove a reaction. Message actions also include three quick choices, initially thumbs up, fire and heart. Repeated choices stay near the top longer. Click a reaction chip to toggle your own.

On servers with custom emoji enabled, the palette tab in the picker lists server icons. Use More for additional pages. Search works across built-in and custom emoji. Add emoji opens an image chooser and name field. Use up to 64 letters, digits, hyphens, underscores or plus signs. Static images are scaled down to fit 80×80. The client limits images to 512 KiB, and the server can impose additional limits. Use Remove and select an icon to review deletion. Confirming deletes it for the entire server if authorized.

## Editing and last-message shortcuts

With an empty composer, press Up to edit your latest loaded message. Shift+Up opens the latest thread. Ctrl+Shift+backslash opens reactions for the newest message. Sending `+:eyes:` adds a reaction to that message and `-:eyes:` removes it. Substitute any available emoji name.

Edit from the message menu to work on an older post. The editor supports line breaks, formatting shortcuts, Ctrl+Shift+P for preview and removing attachments. Your normal draft stays separate. Saving an empty edit with no attachments asks you to click Delete. Escape dismisses the confirmation. If the content changed on the server, choose Load latest (Alt+L) to replace your text or Keep my text (Alt+K) to retain it. Both choices reload the server's attachments. Review the result before saving. Alt+S saves the edit while keeping a separate composer draft intact. Use Copy text or Copy link from the message menu to share a post.

## Quoting

Choose Quote from the message menu. The [excerpt above the draft](docs/checks/quote.png) stays with this channel or thread through a restart. Click its × to cancel. A sent quote includes a link and readable Markdown in other clients. Clicking an excerpt or a link to a post on the active server opens the original in context if you still have access.

To include just a few words, drag across the text and choose Quote selection. The attributed lines are inserted as editable Markdown at the cursor. The surrounding draft stays in place. Escape clears a selection.

## Forwarding

Choose Forward and search for a joined conversation or a person. Select a result with the arrow keys and Enter, add an optional comment and choose Forward or Ctrl+Enter. Escape cancels. Only posts from public channels can go to another conversation.

Permalink sends a link using the server’s Site URL. Recipients with access see the original when Mattermost supplies a preview. Text copy sends the original Markdown as a separate message with attribution. This mode requires a post without attachments. Changing the mode saves the preference for this account. The message menu also has controls for copying the text, a team-independent redirect and a team permalink.

## Priority and reminders

Click the flag in the composer to mark a new post Important or Urgent. The priority stays with the draft until you send it or reset to Standard. Depending on your server and license, you can request acknowledgements or repeat notifications for an urgent mention. Recipients can acknowledge a request on the message and undo within five minutes.

Click the bell on a message, choose a preset or enter a future local time as `YYYY-MM-DD HH:MM`. Mattermost sends a direct message from System when the reminder comes due. Open its preview to return to the original conversation. Private confirmations appear in the current channel and stay out of cached history.

## Drafts

Choose Drafts above the channel list or press Ctrl+Shift+D. The list includes replies and drafts for conversations in this workspace, with the most recent edits first. Click the text to resume writing in its channel or thread. The send and discard icons each ask for confirmation. Escape returns to the conversation.

When your server permits synced drafts, Murmur follows your Mattermost account preference. Use the cloud button in Drafts to change it. With sync on, the message, quotation, priority and existing remote file references can appear on other devices. Commands and drafts with local files stay on this device. Turning sync off leaves existing copies on the server. If another device edits the same draft, review the versions and choose which one to keep. See [the conflict example](docs/checks/drafts.png).

## Scheduling messages

On a licensed server with scheduled posts enabled, use the calendar beside Send or Ctrl+Shift+Enter with a draft. Choose a preset or enter a future local date and time. If supported, turn on weekly delivery to repeat at the same local time in the displayed time zone. Ctrl+Enter confirms and Escape returns to the original draft. Scheduling requires a server connection.

Open Drafts → Scheduled or press Ctrl+Shift+Enter with an empty composer to review queued messages for the team and direct conversations. Edit the text or date, cancel delivery, or confirm Send now. Sending immediately creates a post and then removes the schedule in a separate request. If removal fails, check the list before trying again. An outstanding schedule can still deliver a duplicate. See [verification and limitations](docs/checks/composer.md).

## Filtering mentions

Open Mentions → Filters. Choose a team, type part of a channel name to narrow the choices, select one or more destinations and apply. Direct matches @username, Keyword matches your notification words and enabled first name, and Group uses mentionable groups on supporting servers. Click a filter chip to remove it. Select Mentions again to clear all filters. Opening a cross-team result switches the current team.

## Activity

Choose the pulse icon next to the team name or press Ctrl+Shift+A. Activity shows conversations across signed-in accounts without advancing their read markers. Use Ctrl+F to filter, the arrow keys to select and Enter to open. Use the check beside a conversation to mark just that row read. **Mark shown read** asks for confirmation and shows a count per account. Escape cancels the confirmation or returns to the previous view. F5 refreshes the list. See [filters, limitations and verification](docs/checks/activity.md).

## Typing and availability

The conversation title shows who is typing in the current channel or thread. The desktop client reports observed activity once a minute while active. Set a manual status in your profile to control availability. See [typing and presence checks](docs/checks/signals.md).

## File search and recent queries

Use Ctrl+Shift+F for channel files. Choose Documents, Images or another type to narrow the results. Preview a file or choose Show in context to reach the original post. Open Queries → Recent to revisit or clear local history. Saved queries appear above the channel list and are searchable with Ctrl+K. See [file search and history](docs/checks/search.md).
