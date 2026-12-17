# Sharing attachments

Use the paperclip or Ctrl+U in a conversation. [Drag files into the conversation](file-drop.png) or [paste a screenshot](clipboard.png) into the composer. Long clipboard text exceeding the server's post length becomes a UTF-8 text file. The draft keeps its caption. Each queued chip removes one attachment. The picker and the preparation worker retain the account, channel and thread that initiated the operation.

Murmur checks up to ten regular, nonempty files as a batch and reopens them at send time. It checks the current server policy again before uploading. Keep selected local files in place. A later modification can change the bytes sent. Clipboard captures use a separate encrypted file per attachment with a random key in the account's encrypted workspace. The file is retired after the workspace no longer references it. A startup sweep after a 24-hour grace period handles abandoned ciphertext. Clipboard images are limited to 32 million pixels, 16,384 pixels on either axis and 32 MiB of encoded data. The same byte limit applies to pasted text. Local attachments prevent draft upload until resolved.

## Verification

Run the following via `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/<check>` on Linux with the disposable Mattermost Preview server described in the README. The clipboard scripts require xclip. The drag test helper needs Python GObject introspection and GTK 3.

- `check-paste` uses native X11 selections and checks restart before send, exact PNG and long text bytes after server download, one post, and eventual local cleanup.
- `check-drop` drags two files from a separate GTK process immediately after keyboard input. It checks the request order and retrieves both original filenames and contents through REST. Mattermost can return IDs in a different order.
- `check-disabled` overrides only the client configuration on a loopback relay. It verifies Ctrl+U, image paste and file drop cannot stage or upload when sharing is disabled, then verifies a text message still sends.
- `check-picker` is a local portal check using Nautilus. It attaches a text file via Ctrl+U and verifies a captionless post. Hosted Linux CI runs the first three checks.
- Shared Rust tests cover two account paths, tampered ciphertext, missing files, size boundaries, disabled uploads, bitmap conversion and restoration of a pending thread reply. A real server round trip verifies both a selected text file and a pasted PNG.

Windows clipboard, Windows Explorer, Wayland and Linux file-manager clipboard formats still need end-to-end checks.
