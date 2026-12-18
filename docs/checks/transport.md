# Desktop login and transport

The v0.1.2 comparison uses MatterLeast a6ca36e7 on Linux and Windows. The reference includes [the CA bundle change](https://github.com/Ri0n/matterleast/commit/d95cec87f2f6cf84b88176d5759922b6686563a0). The portable v0.1.0-alpha files predate this work.

| Behavior | MatterLeast reference | Exercise on both desktops |
|---|---|---|
| Default and optional certificate trust | `sources/application/BundledCaCertificates.cpp`, `tests/extra-ca` | Normal and opt-out builds, extra PEM and DER files, invalid inputs, HTTPS and WSS |
| Desktop request profile | `tests/NetworkRequestTest.cpp` | HTTP/2, language, common headers, upload overrides, safe redirects |
| Session cookies and CSRF | `sources/backend/NetworkSessionContext.cpp` | Same-origin admission, mutation headers, replacement, expiry, logout and two independent identities |
| Account transport lifetime | `tests/HttpConnectorSessionTest.cpp` | Isolate storage, anonymous requests, pending reads, mutations and resets |
| Login and session restore | `tests/LoginBootstrapTest.cpp`, `tests/SessionTokenStoreKeyTest.cpp` | Probe login methods, validate pinned identity, cancel, classify gateway failures and retry after interruption |
| Server controls | `tests/ServersWorkspacePageTest.cpp`, `tests/BackendMultiServerLoginTest.cpp` | Independent accounts, recovery, explicit disconnect, verified server changes and duplicate detection |
| Live connection continuity | `tests/WebSocketContinuityTest.cpp`, `tests/WebSocketPostedReplayTest.cpp` | Configured endpoint, authenticated hello, replay, gaps, retry pacing and route changes |
| Disconnected operation | `tests/ApplicationStartupTest.cpp`, network fallback settings | Poll active conversations and unread counts while the socket is down. Stop polling on recovery or deliberate disconnect. |

## Certificate trust

The standard Linux and Windows binaries contain the [MatterLeast CA bundle](../../core/certificates/matterleast-ruca-bundle.pem). It adds the Russian Trusted Root CA to the WebPKI and operating system roots used by Murmur. Both Russian Trusted Sub CA certificates can complete a chain when the server omits its issuer. Rustls checks each server name, signature and certificate path, including the validity and path constraints of the issuing certificates. The additional trust applies to **any hostname** in Murmur. It affects sign-in, API calls, uploads, downloads, media and secure WebSockets. The application leaves the operating system and external browsers unchanged.

| Certificate | Serial (hex) | Expires (UTC) | SHA-256 of DER |
|---|---|---|---|
| Russian Trusted Root CA | 1000 | 2032-02-27 | `d26d2d0231b7c39f92cc738512ba54103519e4405d68b5bd703e9788ca8ecf31` |
| Russian Trusted Sub CA | 1002 | 2027-03-06 | `bbbde2103e790b999ec62bd03cf625a5a2e7c316e10afe6a490eedead8b3fd9b` |
| Russian Trusted Sub CA | 1005 | 2029-07-19 | `2155785036c900dbb5f1bb2a1569c80c55595bd6bf94867a29bbddbc7d88a3f2` |

For a build without these additions, use `cargo build --release --locked --no-default-features --bin murmur`. This still honors roots supplied by the operating system and any explicitly configured deployment certificates.

To include your own trusted public CA certificates, set the build environment variable `MURMUR_EXTRA_CA_CERTIFICATES` to a semicolon-separated list of PEM bundles or single DER certificates. Paths can be absolute or relative to the repository root. Add only CAs that should authenticate every hostname used by the client. Never supply private keys. Empty, malformed and non-CA files fail the build. The resulting program can run without the files.

```sh
MURMUR_EXTRA_CA_CERTIFICATES='certs/office.pem;certs/lab.der' cargo build --locked --release
```

Run `cargo test --locked -p murmur-core --lib tls::` for the fingerprints, bundle integrity, TLS 1.2 and TLS 1.3, both issuer paths, missing issuers, incorrect names and expired certificates. The tests use isolated loopback HTTPS and WSS servers and fresh keys. Run `python3 scripts/check-ca` to exercise custom builds. The portable checks also look for the exact PEM bytes in each executable before publication.

## HTTP sessions and sign-in errors

Use HTTPS whenever possible. A bare hostname always selects HTTPS. Legacy HTTP requires explicit permission for the normalized server name, port and installation path. Murmur blocks discovery, credential entry and saved-session retries before confirmation. The exception stays in the current connection attempt. It cannot be supplied by a link, saved in the OS vault, transferred by editing the address or used to downgrade a saved HTTPS account. A remembered HTTP account opens disconnected. For local testing, only the loopback names `localhost`, `127.0.0.1` and `::1` bypass the prompt.

Each account owns a reqwest connection pool and an in-memory `cookie_store` jar. Its requests carry the Mattermost Desktop 6.3.0 profile, Murmur version, locale and XMLHttpRequest header. TLS supports HTTP/2 and HTTP/1.1. A validated login supplies the session cookie or Token header. A saved token can also supply MMAUTHTOKEN. MMCSRF supplies the mutation header when available. Uploads include the current socket ID. WebSocket upgrades use the server Origin and attach cookies only on the matching origin. The application rejects credentialed redirects on login or writes. It follows at most five API redirects for same-origin reads inside the installation.

External artwork does not receive session headers or contribute cookies. A change of transport cancels pending requests for only the affected account. A pending GET can be sent again through the replacement pool. A write may already have reached the server, so it is never automatically repeated. Logout clears credentials and prevents reuse of the old transport.

- `cargo test -p murmur-core --lib transport::` exercises cookie rotation and deletion, explicit headers, origin boundaries, concurrent accounts, held requests, redirect isolation, cancellation and logout.
- `cargo test -p murmur-core --lib auth::` checks error messages and redaction, HTTP status, server identity, expired sessions, MFA and recovery links. An HTTP 401 on a session check is definitive only with a matching status in the JSON body and a Mattermost API error ID.
- `scripts/check-desktop-chat` checks the native login, wrong-password retry, session headers, WebSocket and posts on both platforms. `scripts/check-login` reads a redacted error from the desktop clipboard, then exercises registration, a real password rejection and MFA on an isolated local server.

## Private media cache

Once the server verifies an account and its encrypted workspace opens, Murmur can reuse complete avatar, team icon, custom emoji and file image responses. The private cache uses `http-cache-semantics` 3 (BSD-2-Clause) for freshness and conditional requests. Only approved media routes and numeric version parameters qualify. Files require server revalidation on every reuse, even during their freshness period. Credentials, cookies, external images, messages, partial bodies, ranges, responses marked no-store and downloads are excluded.

The directory name is derived from the verified account, and the full URL including the image version determines the entry name. Entries use XChaCha20-Poly1305 with the workspace key, a fresh nonce and authenticated URL digest. Moving bytes to another file or account invalidates them. Up to 1,024 entries of at most 4 MiB each share a 64 MiB limit per account. A network reset keeps the partition. Removing an account or receiving a deletion or access revocation clears its cache. A cache miss or disk error falls back to the network. The managed downloads history and drafts remain separate.

`cargo test -p murmur-core --lib transport::tests::assets` covers authenticated reuse, restart, image versions, conditional GET, permission denial, corrupt or substituted files, a mismatched account key, incomplete transfer, private response headers and revocation during a request. `scripts/check-inline`, `scripts/check-gallery`, `scripts/check-integration` and `scripts/check-managed` exercise live uploads, rendering and download behavior.

## Live connection recovery

The authenticated server configuration can select a separate WebSocket URL or port. Murmur keeps the API origin for the upgrade. It sends the challenge to the configured endpoint and includes the session cookie only on the API origin. HTTPS sign-in requires WSS. A plain HTTP loopback test server may use a second port on the same host. For an explicitly confirmed remote HTTP server the socket uses the confirmed host, port and path. Server overrides cannot move that plaintext connection. Configured queries, fragments and user information cannot supply credentials.

An authenticated hello or a contiguous replay on a known stream marks the connection ready. A changed stream or sequence gap forces reconciliation of the account catalog. Heartbeats run every 30 seconds with a 10-second timeout. Failed connections retry after 1.5, 4, 15, 30, 60 and then 120 seconds. **Retry now** advances the next attempt. An interface change or window activation can request a probe or advance a retry once per interval. One local interface observer uses `if-addrs` for all accounts. It never contacts an external connectivity service. A suspected expired login wakes the account worker even during backoff. Only a verified session check can expire the account.

`cargo test -p murmur-core --lib live::` covers configured ports, origin and cookie boundaries, authentication, heartbeat, contiguous replay, gaps, cancellation and retry pacing. `scripts/check-desktop-chat`, `scripts/check-signals`, `scripts/check-session`, `scripts/check-restore` and `scripts/check-workspaces` exercise live updates, independent sockets, account recovery and focus changes.

## HTTP fallback

Open **Account → Connection settings** using the globe button or **Ctrl+Alt+W**. From the first sign of an outage, Murmur checks for messages in open channels and threads every 5 seconds and for unread counts in other known channels every 300 seconds. Each can be changed to 1–86,400 seconds. Save with **Ctrl+Enter** or cancel with **Esc**. The account's encrypted workspace retains these choices.

A channel and multiple detached threads share a single request. A cursor advances only for that channel. An independent membership refresh skips active conversations, unknown channels and outdated responses. A verified live connection, account shutdown or a closed view invalidates outstanding work. Recent history and new HTTP or socket deliveries use one bounded record of message IDs per account to prevent duplicate alerts during replay.

- `cargo test -p murmur-core --lib fallback::` checks request paths, intervals, stale replies, deduplication and recovery when the cursor no longer exists.
- `scripts/check-network` opens the desktop, edits both settings, checks input validation, cuts off WebSocket upgrades and posts from a second user. It verifies cursor movement, background counters, backoff, manual retry, cessation of polling after recovery and settings after restart.

## Deletion origins

Only a request to delete an owned top-level post marks it for local removal. A matching server event consumes the marker once, regardless of which response arrives first. Failed requests, account shutdown and transport restarts clear the relevant markers. A remote deletion leaves a content-free placeholder where the post was visible. The same applies to deleted thread replies. Old history responses cannot replace it. The placeholder stays out of encrypted history, selection and editing.

## Upload diagnostics

Set `MURMUR_TRACE_UPLOAD=1` for one run and capture standard error. The default is off. `murmur.upload` reports the HTTP version, status code, elapsed time, numeric body length when known, content category and presence of specific headers. `murmur.tls` records TLS version and cipher suite separately at handshake time because multiple transfers can reuse one connection. Neither trace prints raw headers, identifiers, hosts, paths, bodies, certificates or credentials. A process with another logger already installed retains that logger.

To check the trace with local fixtures, run `MURMUR_TRACE_UPLOAD=1 cargo test -p murmur-core --lib -- transport:: tls:: --nocapture`.

## Account isolation and recovery

See [Disconnect and change servers](signin.md#disconnect-and-change-servers) for the UI. A versioned credential stores the original workspace address, verified server user ID, last login identifier, current address, session token and disconnect preference together in the OS vault. A normal restore is pinned to the current address. The stable account key uses the original canonical address and the verified user ID. All accounts claim both the stable key and current endpoint identity before opening encrypted data. Only an explicit edit with a fresh sign-in can change the address. Updating an existing credential rechecks its previous token and duplicate registrations under the vault lock.

The device layout and saved account index are validated before use. An unreadable layout keeps the original file and suppresses automatic connections. A damaged credential does not remove other accounts. Murmur reads its earlier single-account token and its previous multi-account entries. Migration occurs after verification and a successful vault write. A malformed legacy token is preserved.

The core tests `accounts::tests::versioned_identity_and_migration`, `accounts::tests::claim_and_reauth_check_precede_private_storage`, `workspaces::tests` and the isolated `tests::local_conversation` cover URL normalization, legacy formats, account ownership, duplicate and stale changes, vault round trips and replacement. `scripts/check-session`, `scripts/check-restore`, `scripts/check-servers`, `scripts/check-workspaces` and `scripts/check-links` exercise the desktop transitions.
