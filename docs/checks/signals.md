# Live typing and presence

Murmur sends a typing signal for a focused, nonempty composer when the server permits it. Signals carry the channel ID and parent ID. They never include draft text. The interval follows the server configuration, defaulting to five seconds. A known member count at or above the server limit suppresses typing. When the member count is unavailable, the client follows MatterLeast's behavior for an unknown count. A disconnect discards outstanding signals. New activity cannot cause an old connection to send again.

The [conversation header](typing.png) names the active writers. Only the matching channel and thread accept typing. The timer expires each user independently. A new post clears that user's indicator only in its own context. Refreshing a profile or editing an old post doesn't extend typing.

Run `scripts/isolated-test scripts/check-signals` with python3-pil and python3-websocket under Xvfb at 1280×900. It passed with Noto and DejaVu Sans on Linux. A second authenticated user observes the actual channel and parent IDs. A wrong-context event leaves the header unchanged. A matching event changes it, an unrelated post leaves it visible and a matching post restores it. The script checks the first user's manual Do Not Disturb selection after input.

Core tests in `core/src/signals.rs` use controllable instants to check expiry, profile-independent identifiers, rate limits, server overrides, stale packets, unknown input, the one-minute active window, resumption and reconnect. Automatic updates carry `manual: false`. The client stops sending them after 60 seconds without evidence of activity. The server applies its away timeout. Native desktop testing is tracked separately.

## Desktop activity sources

Windows reads the session's last input time. Linux on X11 uses the screensaver extension. On Wayland, a new idle watch starts with unknown activity. A resume or two observed threshold intervals after compositor acknowledgement provide evidence of recent input. XWayland is never used as a desktop-wide clock. When a probe fails, observed GPUI keyboard, mouse and wheel events remain available. Neither the probe nor the publisher records input contents.

The X11 probe ran successfully on Xvfb with `xvfb-run -a cargo test -p murmur --lib x11_query_reports -- --ignored`. Tests exercise the Wayland evidence state machine and a backward clock discontinuity. A Windows test checks the system timestamp in desktop CI. End-to-end testing against a physical Wayland session and Windows idle transitions remains open.
