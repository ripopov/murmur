# Interactive messages

Use an existing integration from a channel, thread or search result. Cards support Markdown, short fields side by side, coloured edges, titles, links, timestamps, fallback text and footer formatting. A webhook keeps its badge even when the server allows the sender to provide a display name and icon.

![Card with buttons, fields and options](integration.png)

Choose an action or open the menu next to it. For people and channels, type part of the name. Murmur filters the local list immediately, queries the account directory, then merges results by ID. Arrow keys move the highlight and Enter confirms a search result. Escape closes the list.

![Looking up a reviewer](integration-reviewer.png)

A pending action locks this post’s controls. A rejection restores the menu’s server default. A successful response may offer a destination to open. Only the authenticated Mattermost action endpoint receives a choice and its optional opaque cookie. The client ignores embedded integration endpoints. The encrypted recent post cache excludes action data.

## Verification

Run the following on Linux with the [local Preview setup](../../README.md) and CI dependencies.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-integration
```

The test creates a post on Preview and searches real users and channels. A loopback integration checks the authenticated requests, delays one callback and rejects a choice once. The test verifies a disabled button, duplicate suppression, rejection, retry, keyboard selection and the actual IDs delivered. Core tests cover override settings, disabled or malformed actions, default options, restricted content, safe links, ephemeral messages, redaction and cookies.

The [reference versions](../parity/README.md) include Mattermost 12.2.0. Verification with external integrations, other roles, enterprise search and native Windows interaction remains open.
