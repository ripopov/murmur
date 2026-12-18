# Desktop login and transport

The v0.1.1 comparison uses MatterLeast a6ca36e7 on Linux and Windows. The reference includes [the CA bundle change](https://github.com/Ri0n/matterleast/commit/d95cec87f2f6cf84b88176d5759922b6686563a0). The portable v0.1.0-alpha files predate this work.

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
