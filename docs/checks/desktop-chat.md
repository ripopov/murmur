# Native desktop chat check

`scripts/check-desktop-chat` launches the same debug binary used in the other desktop checks and drives the real GPUI sign-in form, sidebar and composer. It checks the authenticated user and live connection, opens Design, leaves an unsent draft, opens Team and sends there, then returns to Design and submits the restored draft. Both channels must receive their own read markers. The server checks the two message bodies, channel IDs, distinct pending IDs and empty thread roots. It also echoes each post over the WebSocket. Both platforms finish by clicking Quit in the account menu and checking the exit code. The Windows test first sends a normal close request, checks that the signed-in window hides while the process stays alive, then shows the same window through Win32.

A synthetic workspace on an ephemeral loopback port keeps this test independent of Docker on Windows. The HTTP handler has no upstream. The Windows driver uses pywin32 messages addressed to the launched process's window and requires a disposable GitHub-hosted desktop. The Linux driver uses X11 under a temporary home and isolated keyring. Run it from a built checkout with the same dependencies as CI.

```sh
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test python3 scripts/check-desktop-chat
```

Local X11 checks passed with Noto Sans and with the fallback font on a single CPU. Windows results belong to the corresponding Windows CI job. The fixture checks application interaction and request contents only. It does not cover physical keyboard layouts, real Windows server connections, production identity providers or notification delivery. Linux also runs `scripts/smoke`, `scripts/check-read`, `scripts/check-compose` and `scripts/check-drafts` against Mattermost Preview.
