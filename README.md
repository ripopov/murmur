# Murmur

Early Rust Mattermost client. [Parity tracking](PARITY.md) records remaining work against MatterLeast a6ca36e7. Do not migrate a working profile yet.

Run `cargo run --locked` with rustup on Linux. See [.github/workflows/check.yml](.github/workflows/check.yml) for Linux dependencies and the Windows build job. Kit 1.0 reexports GPUI 0.3.0. Check with `cargo tree -i gpui`. The workspace pins stable Rust 1.100.1.

Use HTTPS or loopback HTTP. Enter your login and password, or leave login blank and paste a personal token. Select a team and channel. Enter sends text and Reply sets the thread root. Refresh requests the latest 100 posts. History is memory-only. Sign out removes the locally saved session, without revoking personal tokens. A single active account is supported. Drafts and last selection use encrypted snapshots keyed by server and user. A locked or unavailable OS vault may prevent persistence. Keep a separate copy of important text. Pending sends are not durable.

## Verification

Run the three checks from goal.md. For integration use an empty disposable server bound only to localhost. The tests create accounts and teams. Requires Linux, Docker, Secret Service, Python requests, Xvfb, xdotool and cargo-llvm-cov with llvm-tools-preview.

```sh
docker run --rm -d --name murmur-local -e MM_TEAMSETTINGS_ENABLEOPENSERVER=true -p 127.0.0.1:18065:8065 mattermost/mattermost-preview@sha256:f98cb0a49e0173f83dc581762a73158d14f29328cf1064dfe2434bc9f5ed6050
curl --retry 30 --retry-all-errors --retry-delay 2 -fsS localhost:18065/api/v4/system/ping
scripts/isolated-test cargo llvm-cov -p murmur-core --summary-only --fail-under-lines 91.21 -- --include-ignored
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/smoke
docker stop murmur-local
```

Coverage measures all core source files including inline tests. The GUI is a separate binary exercised by the smoke script. The isolated test starts an ephemeral Secret Service. The smoke test restarts Murmur with an unsent draft and verifies one server post after Enter.

## Baseline and compatibility

Intel Core Ultra 7 265K, 91 GiB RAM, Xvfb, empty profile, XCB, extracted MatterLeast v3.2 Linux AppImage. One run measured 156 ms to the first large X window (25 ms polling) and 64,372 KiB RSS after five seconds. This is provisional. The exact reference checkout needs Qt6WebSockets. Repeat on matched release builds with seeded channels before setting performance conclusions. Proposed limits are 110% of reference median startup and idle RSS over ten runs, 16.7 ms p95 scroll frames, and recovery within ten seconds of network restoration. Scrolling and reconnect benchmarks are outstanding.

Android ARM64 requires a custom GPUI backend. Kit excludes its desktop launcher there. Device input, lifecycle and notification checks remain outstanding. Windows and Android have no local runtime evidence yet.
