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

## Transfers and recovery

Press Ctrl+J in a conversation or select the arrow above the timeline to see [current activity](transfers.png). The list belongs to that account and retains up to 20 finished transfers for the current session. Clear finished removes rows without deleting files. Downloads use Save as and the last successful folder in that account. Show in folder reveals the result. Unavailable folders fall back to Downloads or Home on startup.

The percentage measures bytes read from the source. When all bytes have been read, the client waits for server acceptance or the final disk operation. Cancel prevents the final post or file publication until that step begins. A blocking network operation may take time to finish. A partially uploaded server file can remain unattached. [Retry a cancelled upload](upload-cancelled.png) from the message or [move the message to a draft](upload-recovery.png) for editing. A newer draft is never replaced. Check the conversation before retrying an ambiguous delivery. Separate upload and download workers keep navigation and history requests available.

`check-transfers` holds the second file request on a loopback relay. It changes channels, verifies a real history request, cancels and then releases the request. The test rejects the first post attempt with HTTP 403, moves both files back to the draft, allows time for sync, then checks the exact file IDs and bytes after sending. It also checks that only two file uploads occurred. Mattermost sorts draft file IDs and can omit metadata. The regression test `reordered_upload_ack_without_filenames_keeps_local_order_and_labels` checks that neither case triggers a false conflict.

`check-download` is a local Nautilus portal check. It cancels during a delayed response, verifies no destination exists, retries and compares bytes. The core suite checks no-overwrite publication, cancellation racing final confirmation, mismatched server receipts and outbox recovery. Resume from a byte offset, automatic local file reuse and Windows portal interaction still need verification.
