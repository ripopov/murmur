# Desktop notification checks

The server is the pinned preview image in the desktop workflow. The test uses two independent accounts, a private D-Bus session, an isolated keyring and Xvfb. It does not deliver messages to the user's desktop.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-notifications
```

| Behavior | Observed on Linux |
| --- | --- |
| Focused channel and ordinary non-favorite post elsewhere | No banner |
| Mention in Engineering | Sender, room and escaped body, Open and Mark as read actions |
| Mark as read | Server counter reached zero, the originating conversation stayed focused |
| New message in the same conversation | Older banner was recalled. A stale action could not mark the newer post read |
| Click from a different account | Reply arrived on the original account in the exact destination |
| Another application has focus | X11 urgency hint set. Focus stayed with the other application |
| Return to the message | Read confirmation cleared the banner |
| Sign out | Remaining banners for that session closed. An old action could not mark a post read |

Incoming content is checked against the server's read cursors, channel overrides, the account's status, followed threads and encrypted local preferences. Delayed lookups for another team must still match the active access revision. The application stores up to 32 actionable destinations in memory. Dismissing an item retires the ticket. Tests in `core/src/alerts/tests.rs` and `src/accounts/alerts` cover boundary cases.

Windows uses GPUI WinRT toasts. Linux uses GPUI's underlying notify-rust library because GPUI 0.3.0 cannot dismiss a delivered Linux banner. Physical Windows Action Center and Wayland launcher behavior require separate verification.

## Editing preferences

Open **Notifications** in the account menu or use Ctrl+comma. Ctrl+Alt+N goes directly to the current channel. Alt+1 through Alt+4 switch between device, account, mention and channel settings. Press Ctrl+S to save the whole form, Escape to cancel or Alt+T to ask Mattermost for a test message using the saved settings.

![Local preview and trigger preferences](notification-device.png)
![Per-channel defaults and overrides](notification-channel.png)

Device preferences are local to the signed-in account. For account updates Murmur fetches a current copy and changes only the edited properties. A channel update sends only the changed properties. These two API calls are independent. If the second fails, account changes may already be visible on other devices. The form stays open for a retry.

`scripts/check-alert-settings` runs in the same private environment. It intercepts one save with HTTP 503, verifies that retry preserves the user's edits, checks the channel membership and user profile on the real server, and restarts the desktop. An explicit channel block silences a mention. A mention in a different channel displays a private alert with sound suppression and no sender or body. Tests in `core/src/alerts/tests.rs` cover per-thread overrides and muted channels.

## Highlighting

![Keywords in a conversation](notification-highlights.png)

Murmur uses GPUI Kit's rendered Markdown ranges for username mentions, account keywords and highlight-only words. `scripts/check-highlights` checks words split across formatting, double-click and copy, remote edits and silent matching in a different channel. The clipboard returned the selected word alone. Editing the post removed the old highlights and added the new ones. `scripts/check-quotes` verified partial selection and reply drafts after restart.

## Event sounds

![Event sounds with volume and previews](notification-sounds.png)

Open Notifications with Ctrl+, then press Alt+5. Quiet and Minimal use short Rodio tones. System delegates incoming sounds to the Linux desktop at its configured volume or uses the Windows messaging sound when available. Choose Silent to play only custom overrides. A personal mention can inherit the ordinary mention choice. The Sent cue is off by default. A server or device mute takes priority.

The audio worker opens the default output on demand. It plays up to five seconds of a selected local recording and releases its device after eight seconds of inactivity. Only the path and preferences are stored with the encrypted account state. A removed file stays silent and Preview reports the problem.

`scripts/check-sounds` checks the volume display, Cancel, saving across restart, Linux sound hints and inheritance against a real Mattermost server. Run in Xvfb with `scripts/isolated-test`, which uses a private D-Bus service and a null ALSA device. `scripts/isolated-test cargo test -p murmur --lib isolated_audio -- --ignored` verifies that the output opens and accepts consecutive cues. Unit tests check signal values at half volume, invalid files, mode inheritance and extraction of personal mentions from Markdown. The null device cannot verify physical speaker output.
