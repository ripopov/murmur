# Composer regression checks

The [local server](../parity/README.md) returned a limit of 262,144 characters. These checks use the same isolated Xvfb setup as [thread recovery](threads.md).

- Open Design with a synthetic reader. Select two words, Ctrl+B, Ctrl+Up, Ctrl+Shift+P. The [preview](compose.png) shows bold text, a Unicode wave and a line break while the editor keeps the source. A previous Rust code block has highlighting and a copy control.
- Select the Enter control in the toolbar. Enter and Shift+Enter now insert new lines. Ctrl+Enter sends. The independent REST client retrieved the exact three lines with the bold markers intact.
- Select a label and press Ctrl+Shift+K. The link form takes the selected text and puts focus in the address field.
- Run `scripts/check-thread` on a private X display. In addition to the two-draft restart test, it relaunches again and presses Enter. The test verifies that the consumed draft was not sent twice. It then selects text, formats it using Ctrl+B, opens the toolbar and preview, inserts a second line, sends and checks the raw Markdown on the server.
- Run `cargo test --workspace --all-features` for Unicode boundaries, prefixing selected lines, toggling markers and selection, links, quoting and alias handling. The shared storage test also exercises a retry after starting a new reply.

These checks do not cover every keyboard layout, IME or hardware device.

## Completion and commands

Run `scripts/check-compose` under the same Xvfb setup. The test types a partial username, channel and emoji and accepts suggestions with Tab and Enter, including moving the highlight down and back up. It checks the exact combined message on the server. It runs the server's shrug command, attempts an unknown command and recovers the draft by prepending text. No raw invocation should appear as a post. It also checks the final Markdown of a link inserted using the link dialog. Reproduced locally on Linux. Core fixtures cover changes to a draft during an invocation and the GUI unit tests discard stale results from a different query.

## Emoji

`scripts/index-emoji /path/to/mattermost` reads the [pinned web client](../parity/README.md) and indexes the server's Unicode sequences, categories and identifiers. The 3,300 entries include skin variants and aliases. The index omits artwork and the non-Unicode Mattermost logo. Some Linux installations mix color and monochrome glyphs depending on font fallback.

- Run `scripts/check-compose` to replace a selected word using Ctrl+Shift+E, search for “rolling floor”, verify the stored shortcode, hover the most recent incoming message and add a rocket reaction. The script checks the exact target through the reactions API.
- On the ARM64 emulator, hold the first picker item. [The choice of skin tones](emoji-android.png) appears above the grid. `scripts/android-smoke` selects medium, sends and verifies exactly one message with the corresponding wire name. This catches accidental default selection on touch release.
- The core tests cover the supported tone and gender identifiers and the ranking model. Picker tests check alias priority and variant deduplication.
