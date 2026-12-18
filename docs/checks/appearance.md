# Appearance

Open **Appearance** in the account menu or press **Ctrl+Alt+A**. Each account stores its own choices. The active account supplies GPUI Kit’s theme to the application, including detached windows. The sun or moon beside Appearance switches directly to the other manual mode.

Use **Alt+1** for Light, **Alt+2** for Dark and **Alt+3** to follow the desktop setting. **Alt+L** and **Alt+D** let you edit either mapping without changing the mode. Click a palette or browse with the left and right arrow keys. The sample conversation shows the selected palette even when the other mode is active. **Ctrl+Enter** saves the preview. **Esc** restores the last saved appearance. Both return focus to the composer when a conversation is open.

![Murmur’s color and palette controls on Linux](appearance.png)

## Verification

- `scripts/check-appearance` drives GPUI against local Mattermost Preview on X11. Both Noto Sans and the fallback font on one CPU passed. The test samples painted colors, changes each mapping independently, cancels, saves in a 560 × 550 window, restarts and checks that the original draft and both palettes are still present.
- The storage test opens an earlier encrypted file with and without the legacy light flag. It checks the original file before explicitly saving and reopening a new configuration.
- `core/src/appearance/tests.rs` exercises both reported OS modes, invalid entries, deleted overrides, catalog limits, serialization and minimum contrast for text on each palette’s surfaces. The existing `color` 0.3.3 dependency supplies sRGB luminance and interpolation. It is available under MIT or Apache 2.0 and adds no new transitive dependency. The eight imported palette definitions are attributed in [the MatterLeast notice](../../licenses/MatterLeast.txt).
- Interactive OS changes on physical desktops still need separate verification. See [Mattermost themes](#mattermost-themes) for editing and synchronization checks.

## Mattermost themes

Open **Appearance** with **Ctrl+Alt+A**, then choose **Mattermost** or press **Alt+M**. Murmur loads this account’s saved themes and current server permissions. The active team’s preference takes priority over the account theme, followed by the server default.

To use the colors you already have in Mattermost, choose **Follow saved theme** (**Alt+F**) and save Appearance with **Ctrl+Enter**. This changes only Murmur. Updates from another client appear automatically, including changes made while Murmur was disconnected. Local palettes and font choices are kept. Select **Light**, **Dark** or **System** in Appearance and save to return to local colors.

![The native Mattermost theme editor with Indigo selected and the sidebar colors expanded](mattermost-themes.png)

### Edit and save

1. Choose **This team** (**Alt+T**) or **All teams** (**Alt+A**). Choosing **All teams** replaces every team override on this account. To remove just the active team's override, choose **Use default** (**Alt+I**). The preview then shows the inherited theme. Choosing **Customize** at that point starts a new team override from those colors.
2. Select Denim, Sapphire, Quartz, Indigo or Onyx with the mouse or arrow keys. The administrator can restrict the list or disable editing. To start from a local palette, choose **Use local palette** (**Alt+L**).
3. Choose **Customize** (**Ctrl+E**) to change individual colors. **Tab** and **Shift+Tab** move between controls. Click a swatch for the color picker or press **Enter** on a field to select its hex value. **Enter** accepts the value, and **Esc** cancels the field edit. Colors are opaque sRGB.
4. Choose **Review changes** (**Ctrl+Enter**). Check the destination and the number of team overrides to be removed. **Esc** returns to editing. **Save & follow** (a second **Ctrl+Enter**) updates Mattermost and saves pending Appearance changes for this account.

Before confirmation, the preview is local. **Esc** backs out one level at a time. If the team, server permissions or saved theme changes during editing, use **Ctrl+R** to reload. Copy any unsaved colors first. Murmur checks permissions and the affected preferences again before writing and reads back the result. Mattermost writes the account theme and deletes overrides in separate requests, in batches of up to 100 deletions. An interrupted save can leave some changes applied. Reload to review the server state before retrying.

Shortcut | Group | Controls
---|---|---
**Alt+1** | Sidebar | Background and text, unread text, hover, active border and text, team header and text, team bar
**Alt+2** | Messages | Background and text, new message divider, links, button and label, errors
**Alt+3** | Indicators | Online, away, do not disturb, badge and label, highlighted mention and text
**Alt+4** | Code | GitHub, Monokai, Solarized Light or Solarized Dark

A screen reader can identify the selected preset and the color field’s current hex value. Opening a field moves focus to its named hex input. Review moves focus to the confirmation dialog, whose name includes the destination and any overrides to be removed. The first action is **Keep editing**.

**Copy JSON** (**Ctrl+C**) and **Paste JSON** (**Ctrl+V**) exchange a Mattermost theme with the web client. Outside a color field, shortcuts apply to the entire theme. A copied preset is editable on servers that allow custom themes. Preset-only servers keep its name. The local palette editor uses the separate MatterLeast format.

### Readability

Murmur checks text against the surface where it appears, including the team header, unread and selected channels, hovered rows, account bar, mentions and buttons. It adjusts low-contrast foregrounds toward white or black to reach 4.5:1 without changing the saved colors. The active channel stripe, presence outline and primary button fill use at least 3:1 contrast against their base colors. If a hover or mention fill would disappear into its background, Murmur separates them in the preview and conversation. Changing a theme repaints existing posts, including code blocks and highlighted mentions.

![Denim with a dark sidebar beside a light conversation](denim.png)

![The same conversation in Indigo with the draft and scroll position preserved](indigo.png)

### Theme verification

The reference is [Mattermost web 12.2.0](../parity/README.md) with the pinned Preview server, open signup and ordinary unlicensed users. Native captures above use Linux, X11 and synthetic data.

- `scripts/check-web-theme` signs the same account into Murmur and the web interface in Chromium. It compares all five saved preset documents, the custom sharing box and the rendered sidebar. It also checks a team override and its removal without reloading either client. A final edit in the web interface checks that an unsaved color stays local and that Murmur copies the exact saved values.
- `scripts/check-server-theme` covers the Kit picker, JSON validation, independent scopes, conflicting changes, opt-in and opt-out, draft preservation and restart.
- `scripts/check-theme-editor` traverses the five presets and every color by keyboard, including at 560 × 550. It reopens Indigo and compares all four code profiles in the preview, on the saved post and after restarting Murmur. It also checks live changes and the inline tint against black and white.
- `scripts/check-theme-accessibility` inspects the Linux AT-SPI tree on an isolated bus. It checks keyboard focus, the active preset, the color value before and after an edit and both confirmation destinations. On Windows, `scripts/check-theme-reader.ps1` queries UI Automation inside the test client while `scripts/check-desktop-chat` edits a theme. These checks cover what the client exposes to assistive technology. Listening with a screen reader is a separate manual check.
- `scripts/check-sidebar-contrast` tests a dark local sidebar beside a light conversation and the reverse. It also checks the active stripe, hover, presence ring, selected controls and pressed button when every saved color is black, gray or white.
- `scripts/check-themed-mentions` samples the active stripe, unread text, hover, badge, presence and low-contrast labels. It switches between light and dark surfaces with the unread filter active and checks icon colors after deactivation. It checks that highlighted mentions move when a post is edited and copy as normal text.
- `scripts/check-theme-policy` uses real preferences with a local proxy for configuration responses. It covers revoked access, failed refresh, recovery, a team switch during review and independent updates across two signed-in users on the same server.
- `scripts/check-desktop-chat` drives native Linux and Windows clients against a loopback fixture. It checks review, keyboard editing, exact writes, WebSocket updates and reconnect recovery. It also reopens the saved preset, uses the mouse to edit all 14 sidebar and status fields as well as chat and link colors, then checks cancellation. It tests three monochrome themes, renders all four code schemes on one live post, and checks all three presence indicators and both mention badge colors. The [hosted Windows run](https://github.com/ripopov/murmur/actions/runs/50229243711/job/154915067084) checked all five sidebar colors, title contrast, the monochrome cases and the four code profiles at 960 × 680 and 96 dpi. This test uses GPUI’s HWND swap chain to read only the test window’s client bitmap.
- [Core tests](../../core/src/appearance/server/tests.rs) exercise invalid data, legacy names, clipboard conversion, permissions, conflicts and interrupted batch deletes. [Theme tests](../../src/theme.rs) check foreground contrast on each preset and deliberately conflicting custom colors.

Run the checks from the repository root after [setting up the disposable Preview server](../../README.md#verification) and building with `cargo build --locked`. The accessibility check uses PyGObject, `at-spi2-core` and `gir1.2-atspi-2.0` on Ubuntu. The two-client check also uses Google Chrome or Chromium and the Python Playwright package (1.66.0 in CI). None of these test tools ship with Murmur.

```sh
for check in server-theme theme-editor theme-accessibility theme-policy themed-mentions sidebar-contrast web-theme
do
    xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test "scripts/check-$check" || exit 1
done
```

[Preset values](../../core/src/appearance/server/presets.json) were checked against the running web client. See the [Mattermost notice](../../licenses/Mattermost-compiled.md). GPUI Kit handles color entry and code rendering. Murmur reuses the already locked Syntect backend and [two-face theme collection](../../licenses/two-face.md) for language-specific token colors. Individual token accents may differ from the browser’s syntax highlighter.

## Custom palettes

Open **Appearance** and choose **Customize** or press **Ctrl+N** to copy the selected palette. **Ctrl+E** edits a MatterLeast or custom palette. Murmur Day and Murmur Night always open as copies. Pick a color field to enter a hex value or use the Kit picker. Pattern opacity applies to the wallpaper in bubble layout. The preview uses a smaller copy of the same tile.

**Ctrl+Enter** applies the editor to the preview and **Ctrl+Shift+Enter** keeps the original by saving a copy. Then save Appearance to persist the preview or press **Esc** to undo all changes. **Delete** removes a custom palette or resets a modified built-in. The active mode falls back to Murmur’s matching palette if its saved choice disappears or changes class.

**Ctrl+S** and **Ctrl+O** export and import one MatterLeast version 1 color scheme as JSON. Choose a new filename when exporting. Files larger than 1 MiB are rejected. **Ctrl+C** and **Ctrl+V** in the palette browser exchange the same JSON through the clipboard. Imported palettes receive new identifiers so existing settings stay intact. The per-account catalog holds up to 128 custom entries or overrides. Opaque sRGB colors use six hex digits. Murmur adjusts low-contrast text at display time without modifying the stored colors.

![Kit palette controls](custom.png)

![Bubble conversation in the Forest palette](wall-live.png)

`scripts/check-palettes` verifies slider and color changes, independent copies, cancellation, reset, clipboard exchange, wallpaper and restart on X11. The optional `MURMUR_TEST_PORTAL=1` run also exercised both native JSON dialogs in an isolated home. The reading, thread, composer and dock checks passed with the tiled timeline. Windows file pickers still need verification.

## Text and message layout

In **Appearance**, choose **Text & layout** or press **Alt+T**. Each account can use different interface, chat and code fonts. Search the installed families by name. **Automatic** uses the platform defaults, preferring Noto Sans on Linux when available. Missing choices keep their stored name and temporarily fall back to the default. Code follows the chat size. A larger interface size gives the sidebar more room and switches to one pane on narrower windows.

Choose **Classic** with **Alt+1** or **Bubbles** with **Alt+2**. In Bubbles, set the width in columns and toggle **Opposite sides** with **Alt+A**. Both the sample and conversation use the measured width of mixed Latin and Cyrillic prose in the selected font. On very wide panes the messages stay together on the left. Smaller panes cap each bubble at 87% of the pane.

**Esc** closes an open font list first. **Ctrl+R** resets the text and layout preview. **Ctrl+Enter** applies the preview in Appearance. Save there with another **Ctrl+Enter** or cancel with **Esc**. A draft stays in the composer across both actions.

![Independent font and layout controls](typography.png)

![A 22 px serif conversation with 16 px interface text](typography-chat.png)

On Linux, `scripts/check-typography` checks the preview width before and after a font search and size change, outgoing bubble position, draft recovery and matching controls after restart. It also checks that the primary button fits the 760 × 565 window at 23 px. Both default and DejaVu-only font configurations passed. Windows font discovery and behavior with missing fonts still need an interactive comparison.
