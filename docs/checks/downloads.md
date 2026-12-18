# Managed downloads

Murmur uses a shared storage limit of 5,120 MiB by default, configurable from 16 to 102,400 MiB. The initial folder is Murmur under Downloads, falling back to the home directory when the OS has no downloads folder. Managed downloads count against the limit, including live reservations in other accounts. Explicit Save as exports and folder exports are outside the budget. Reaching the limit never deletes existing files.

The encrypted catalog uses the OS credential vault and the same authenticated storage mechanism as drafts. Its shared settings and usage totals apply across accounts. Only the matching server and immutable user ID can search or list entries for that account. Removing a history entry hides it from the list and keeps the file on disk. A managed copy still counts against storage while hidden.

- Opening the same attachment checks server file metadata and access. Local reuse requires a file and directory identity match, length and SHA-256. A matching name and size alone do not identify an attachment.
- Identical content under the same name within one account can share a managed copy. A different file is published to a new name. A file created by another program between reservation and publication wins the race.
- A locked temporary file protects active work. A recovery pass can discard only journaled staging files whose identities still match. A completed rename can be recovered after a crash. There is no folder sweep.
- The catalog uses Rust's standard file locking, the existing tempfile, sha2 and chacha20poly1305 crates, and file-id 0.2.3 from notify-rs (MIT or Apache-2.0) for Windows volume and file IDs or Unix device and inode numbers.

Run `cargo test -p murmur-core downloads::` for concurrent quota checks, interrupted staging and publication, restart, permission denial, duplicate names, cross-account isolation and externally edited files. The isolated live-server core check also exercises download, lookup, reuse and clear through the real command path.

## Desktop controls

Use the download arrow beside an attachment to save or reuse a verified copy. Save as always asks for a filename. Open Transfers with Ctrl+J or the arrow in the conversation header. F5 checks the catalog for missing or changed files. The list shows up to 128 completed entries per account, alongside active transfers. You can retry, copy a path, show the file in its folder, or clear finished rows. The list returns after restart for indexed downloads. An unavailable credential vault or damaged catalog leaves explicit Save as available without saving a history entry.

Click the gear in Transfers or press Ctrl+, for [download preferences](download-preferences.png). Pick a folder, enable the prompt for every download or edit the storage limit. Use Ctrl+S to apply or Escape to cancel. The changes apply to all signed-in accounts. Previously saved files stay where they were.

Opening a recognized document, image, audio or video requires confirmation in the transfer row. Murmur checks the saved copy before passing its absolute path to the OS using the existing open crate (5.4.5, MIT). Other extensions can be revealed in the file manager.

Run `scripts/isolated-test scripts/check-managed` under Xvfb against the local Preview server. This covers collisions, persisted preferences, restart, reuse without a second body request, altered files of the same size, missing-file recovery, and clearing history without deleting files. A temporary xdg-open records the path for the handoff check. It prevents launching a personal application during the test. The separate Linux `scripts/check-download` check uses the native portal for Save as. Windows interaction still needs verification.

## Multiple attachments

Select **Save all** on a post to export its visible files to one folder. The adjacent download arrow uses the managed location when prompting is disabled. [Batch progress](download-batch.png) includes an overall count and individual controls. Cancel batch leaves completed files intact and stops pending work in that group. Files with duplicate names receive numeric suffixes. The panel remains available when the source message scrolls away.

`scripts/check-batch` exercises a three-file post on Preview with two identically named uploads and an unrelated local file at the destination. It interrupts the second request, checks the third never started, then repeats the action to verify reuse and exact contents. On Linux with Nautilus, set `MURMUR_TEST_PORTAL=1` for the additional native folder picker cancellation and export checks.
