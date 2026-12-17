# Interactive messages

Use an existing integration from a channel, thread or search result. Cards support Markdown, short fields side by side, coloured edges, titles, links, timestamps, fallback text and footer formatting. A webhook keeps its badge even when the server allows the sender to provide a display name and icon.

![Card with buttons, fields and options](integration.png)

Choose an action or open the menu next to it. For people and channels, type part of the name. Murmur filters the local list immediately, queries the account directory, then merges results by ID. Arrow keys move the highlight and Enter confirms a search result. Escape closes the list.

![Looking up a reviewer](integration-reviewer.png)

A pending action locks this post’s controls. A rejection restores the menu’s server default. A successful response may offer a destination to open. Only the authenticated Mattermost action endpoint receives a choice and its optional opaque cookie. The client ignores embedded integration endpoints. The encrypted recent post cache excludes action data.

## Link previews and artwork

![Artwork and link preview](inline.png)

Select the chevron to collapse or expand a link preview on this device. On your own post, choose **Remove link preview**, then **Remove for everyone** to keep the link and remove its preview. Murmur checks the current post and sender first. Cancel leaves it untouched.

![Preview collapsed locally](inline-folded.png)

![Confirm removing a preview](inline-remove.png)

Preview titles, descriptions and pictures come from Mattermost. Only known file, user picture and emoji routes receive account credentials directly. Murmur uses the account’s image proxy when available. Without a proxy, choose **Load image from** to request an external HTTPS picture without account credentials. Other sites can see a connection when you choose to load a picture directly.

Cards use the existing image decoder with a 4 MiB transfer limit and 448 × 288 pixel thumbnails. A per-account cache holds 24 recent results, with at most eight outstanding loads. It uses the MIT-licensed `lru` 0.19.2 crate with the standard library hash map and no additional dependencies. Revoking access, switching teams or leaving an account clears it.

## Forms from existing commands and actions

When an integration opens a form, check the conversation name at the top. Murmur pairs the request with its action or command on the same account. A WebSocket event alone cannot open a form. If the event supplies a channel, it must match the request.

![Scheduling a release](dialog.png)

Use Tab to move through fields. Choose a date with the calendar, or use the keyboard to move through search results and press Enter to select one. In a multiple selection, click a chip to remove that value. Choose **Attach file** or **Attach files** to add files where offered. Each upload goes to the originating Mattermost channel. Cancelling an upload stops the transfer. Closing the form does not delete files already uploaded.

![Keyboard selection from a remote lookup](dialog-lookup.png)

Press **Ctrl+Enter** or **Ctrl+S** to submit a form with one standard submit button. Where the integration offers multiple actions, choose the intended button. The form stays open on rejection. Correct a highlighted field to retry. Required fields in folded sections become visible on validation errors.

![Server validation with editable answers](dialog-validation.png)

A child form can open on top of a parent. Returning to a refreshed parent keeps edits to compatible fields and removes selections that no longer exist. Submitting a step carries the answers forward. The next step has separate controls and stale responses cannot edit it.

![A child form with multiple selections](dialog-child.png)

![A required section after validation](dialog-required.png)

![A completed review and choice of submit buttons](dialog-checklist.png)

**Escape** closes the current lookup or cancels the form. A requested cancellation notice has an empty submission. Lookups and refreshes can already have sent answers to the integration through the authenticated Mattermost API before cancellation. The desktop app does not contact the callback host directly.

## Verification

Run the following on Linux with the [local Preview setup](../../README.md) and CI dependencies.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-integration
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-inline
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-dialog
```

The test creates a post on Preview and searches real users and channels. A loopback integration checks the authenticated requests, delays one callback and rejects a choice once. The test verifies a disabled button, duplicate suppression, rejection, retry, keyboard selection and the actual IDs delivered. Core tests cover override settings, disabled or malformed actions, default options, restricted content, safe links, ephemeral messages, redaction and cookies.

The artwork check uploads a real chart. It exercises both inline and reference-style Markdown images through the GPUI Kit Markdown extension, using the existing CommonMark parser to resolve reference definitions. Its loopback fixture supplies the webhook and Open Graph metadata and checks that the avatar, author, footer and chart share one image request. It exercises collapse, expansion, cancel and confirmed removal. The second account observes the change and verifies unrelated properties survived the real post update.

The dialog check needs `python3-wsproto`. It signs in to Preview, then a loopback service supplies the optional command replies, socket events and integration endpoints. The check covers both trigger arrival orders, an unsolicited event, required fields, corrected server errors, keyboard lookup, exact multi-step submission, cancellation without answers, child submission, refresh, multiselect, matrix values and separate submit buttons. The core suite also checks uploads, date limits, typed defaults, stale triggers and invalid form definitions. External integration servers, native Windows controls, wider grid layouts, time-entry preferences and the complete accessibility comparison still need verification.

The [reference versions](../parity/README.md) include Mattermost 12.2.0. Verification with external integrations, other roles, enterprise search and native Windows interaction remains open.
