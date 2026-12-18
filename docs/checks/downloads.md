# Managed downloads

Murmur uses a shared storage limit of 5,120 MiB by default, configurable from 16 to 102,400 MiB. The initial folder is Murmur under Downloads, falling back to the home directory when the OS has no downloads folder. Managed downloads count against the limit, including live reservations in other accounts. Explicit Save as exports and folder exports are outside the budget. Reaching the limit never deletes existing files.

The encrypted catalog uses the OS credential vault and the same authenticated storage mechanism as drafts. Its shared settings and usage totals apply across accounts. Only the matching server and immutable user ID can search or list entries for that account. Removing a history entry hides it from the list and keeps the file on disk. A managed copy still counts against storage while hidden.

- Opening the same attachment checks server file metadata and access. Local reuse requires a file and directory identity match, length and SHA-256. A matching name and size alone do not identify an attachment.
- Identical content under the same name within one account can share a managed copy. A different file is published to a new name. A file created by another program between reservation and publication wins the race.
- A locked temporary file protects active work. A recovery pass can discard only journaled staging files whose identities still match. A completed rename can be recovered after a crash. There is no folder sweep.
- The catalog uses Rust's standard file locking, the existing tempfile, sha2 and chacha20poly1305 crates, and file-id 0.2.3 from notify-rs (MIT or Apache-2.0) for Windows volume and file IDs or Unix device and inode numbers.

Run `cargo test -p murmur-core downloads::` for concurrent quota checks, interrupted staging and publication, restart, permission denial, duplicate names, cross-account isolation and externally edited files. The isolated live-server core check also exercises download, lookup, reuse and clear through the real command path.
