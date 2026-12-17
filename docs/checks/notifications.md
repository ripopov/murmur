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
