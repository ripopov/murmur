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

`scripts/check-file-list` pastes two local files from a native X11 URI list, compares names and bytes with the server, checks plain text isolation, and rejects remote paths. Ctrl+V and Shift+Insert check the file list off the UI thread. Windows Explorer, the Windows clipboard and Wayland still need end-to-end checks.

## Transfers and recovery

Press Ctrl+J in a conversation or select the arrow above the timeline to see [current activity](transfers.png). The list belongs to that account and retains up to 128 finished transfers. Indexed downloads persist across sessions. Clear finished removes rows without deleting files. The download arrow [saves or reuses a verified copy](downloads.md). Save as uses the last successful folder in that account. Show in folder reveals the result. Unavailable folders fall back to Downloads or Home on startup.

The percentage measures bytes read from the source. When all bytes have been read, the client waits for server acceptance or the final disk operation. Cancel prevents the final post or file publication until that step begins. A blocking network operation may take time to finish. A partially uploaded server file can remain unattached. [Retry a cancelled upload](upload-cancelled.png) from the message or [move the message to a draft](upload-recovery.png) for editing. A newer draft is never replaced. Check the conversation before retrying an ambiguous delivery. Separate upload and download workers keep navigation and history requests available.

`check-transfers` holds the second file request on a loopback relay. It changes channels, verifies a real history request, cancels and then releases the request. The test rejects the first post attempt with HTTP 403, moves both files back to the draft, allows time for sync, then checks the exact file IDs and bytes after sending. It also checks that only two file uploads occurred. Mattermost sorts draft file IDs and can omit metadata. The regression test `reordered_upload_ack_without_filenames_keeps_local_order_and_labels` checks that neither case triggers a false conflict.

`check-download` is a local Nautilus portal check. It cancels during a delayed response, verifies no destination exists, retries and compares bytes. The core suite checks no-overwrite publication, cancellation racing final confirmation, mismatched server receipts and outbox recovery. Resume from a byte offset and Windows file picker interaction still need verification.

## Image gallery

Click an [image in a conversation](image-grid.png) or Preview in file search to open the [gallery](gallery.png). Left and Right or the mouse wheel navigate the loaded images in order. Home and End go to the ends. Use + or −, Ctrl and the wheel, or double-click to zoom. Drag to pan. Press 0 to reset to fit, Ctrl+R to [rotate](rotated.png), Ctrl+C to copy at the displayed orientation, Ctrl+S to save the original or reveal a previous save, F11 for fullscreen and Escape to return. Copies of animated files use a still frame.

Murmur requests the authenticated server preview for each chat image. On Mattermost Preview 12.2, a 1280 × 720 upload returned a 1280 × 720 preview and a 120 × 68 thumbnail. The worker uses Lanczos filtering at the monitor's pixel density up to 3×. Small images retain their natural size and the tile shows the entire image. A missing, damaged or oversized preview can fall back to the thumbnail. Access denials stop immediately.

Each chat preview has a 4 MiB transfer limit. Up to 12 requests can be pending. Per account the in-memory gallery cache holds at most 64 results and 12,582,912 decoded pixels, releasing GPUI assets on eviction. Moving to a different display scale invalidates pending and cached tiles while leaving an open viewer intact. Original files load only on selection. A delayed result cannot replace a newer selection. The viewer stays inside the window and recomputes fit on resize. The reference client opens a separate viewer. Detached viewing remains open.

The original has a 16 MiB encoded limit and a 16,777,216 pixel limit. Animations can contain up to 180 frames subject to the same total pixel budget. When decoding fails or the image is too large, the viewer can show a labeled server preview. A permission failure stops the request. Save as remains available for originals that cannot be displayed.

Run `scripts/check-gallery` with the isolated Linux Xvfb setup. The script uploads three PNGs as a second user. It checks authenticated requests and looks for fine stripes in the rendered chat tile before selecting the middle picture. A stretched thumbnail loses those stripes. A separate X11 client compares original and rotated copies pixel for pixel. Screen captures verify zoom, pan and exact reset to fit. The relay delays one result while the user changes selection, then checks the clipboard and composer focus. The same checklist was also captured on Linux X11 at [1×](chat-image.png) and [2×](chat-image-2x.png) using GPUI and a local Mattermost server. Other formats have shared decoder tests. Windows and Wayland interaction still need verification.
