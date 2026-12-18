# Appearance

Open **Appearance** in the account menu or press **Ctrl+Alt+A**. Each account stores its own choices. The active account supplies GPUI Kit’s theme to the application, including detached windows. The sun or moon beside Appearance switches directly to the other manual mode.

Use **Alt+1** for Light, **Alt+2** for Dark and **Alt+3** to follow the desktop setting. **Alt+L** and **Alt+D** let you edit either mapping without changing the mode. Click a palette or browse with the left and right arrow keys. The sample conversation shows the selected palette even when the other mode is active. **Ctrl+Enter** saves the preview. **Esc** restores the last saved appearance. Both return focus to the composer when a conversation is open.

![Murmur’s color and palette controls on Linux](appearance.png)

## Verification

- `scripts/check-appearance` drives GPUI against local Mattermost Preview on X11. Both Noto Sans and the fallback font on one CPU passed. The test samples painted colors, changes each mapping independently, cancels, saves in a 560 × 550 window, restarts and checks that the original draft and both palettes are still present.
- The storage test opens an earlier encrypted file with and without the legacy light flag. It checks the original file before explicitly saving and reopening a new configuration.
- `core/src/appearance/tests.rs` exercises both reported OS modes, invalid entries, deleted overrides, catalog limits, serialization and minimum contrast for text on each palette’s surfaces. The existing `color` 0.3.3 dependency supplies sRGB luminance and interpolation. It is available under MIT or Apache 2.0 and adds no new transitive dependency. The eight imported palette definitions are attributed in [the MatterLeast notice](../../licenses/MatterLeast.txt).
- Interactive OS changes on physical desktops, Windows theme interaction and Mattermost theme synchronization still need separate verification.
