# System tray

![Unread channels](tray-unread.png) ![Two conversations need attention](tray-attention.png)

Click the Murmur icon to hide or restore the window. The menu opens Activity, switches to a signed-in account, opens its notification settings and quits the application. Middle-click opens Activity on panels that forward the event. **Keep running on close** applies to the selected account. It starts enabled. If the desktop has no tray, closing the window still exits. Starting Murmur again reveals the existing window.

The blue dot indicates ordinary unread public or private channels. A red number takes priority and counts conversations needing attention across all connected accounts. Two mentions in the same room count once. Direct messages, group messages, manually rewound conversations and unread followed threads also count. Muted channels are excluded. A followed thread remains independent even in a muted room. At 100 the icon shows 99+ and the tooltip retains the count.

Murmur requests the channel memberships and pages of unread threads in the background. The active team, filtered sidebar and current Activity page do not constrain the totals. A burst of changes schedules one request and at most one follow-up during a refresh. Losing access invalidates old results. When the tray is unavailable the indicator stops requesting updates.

## Checks

On Linux with a disposable Mattermost Preview server, run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-tray`. The test uses python3-gi and python3-xlib on a private D-Bus session. It receives real StatusNotifierItem pixmaps at 16, 22, 24, 32, 48 and 64 pixels. The two images above came from that bus. The check covers two mentions of one account and one of another, hiding on close, activation, account selection and logout, a moved and resized window, losing and restarting the panel, second launch, toggling close behavior across restart, quitting from the menu and normal exit without a panel.

Shared Rust tests cover count saturation, direct threads returned in multiple teams, mute exceptions, removed memberships, archives and self-chat. The desktop renderer tests transparency over an opaque source, exclusive red and blue badges, digits and overflow through 128 pixels. The Linux backend uses ksni and x11rb. On Wayland the GPUI window is minimized and activation is subject to compositor policy. Windows uses tray-icon, muda and WinSafe. Physical panel interaction on Wayland and Windows still needs verification.

The application mark is in [assets](../../assets/io.github.ripopov.Murmur.svg). The tray renderer uses the same resvg release as GPUI. DejaVuDigits.ttf is a [licensed DejaVu Sans Bold subset](../../assets/DejaVu.txt) for legibility without system font discovery. Regenerate it with `pyftsubset DejaVuSans-Bold.ttf --text='0123456789+' --output-file=assets/DejaVuDigits.ttf --no-hinting`.

## Window placement

The main window and popped-out media have independent normal bounds and maximize state. Fullscreen playback leaves these values alone. Murmur checks the saved center against the available monitor work areas, clamps the size and position within a matching work area and centers on the primary display if the old one is unavailable. The Wayland compositor controls final placement. The local `murmur/windows-v1.json` contains only window geometry and flags. Writes replace the file atomically and drain on quit.

`scripts/check-window` ran under Xvfb at 1280×900. It found the application icon, moved the window to (207, 124), issued ten resizes ending at 800×600 and closed it. Two relaunches reproduced all four values exactly. Injecting invalid horizontal and vertical positions independently centered the window. A truncated file returned to the default size. Rust tests include negative monitor origins and separate media bounds. The Windows job runs `scripts/check-window.ps1` on a clean profile to check the native visible rectangle before and after a normal close and relaunch.

After CI run 50130878937 closed the window without leaving a placement file, the placement writer was moved off the shared pool. The close handler samples the final bounds. The X11 check now closes immediately after the resize burst and also tests resizing without moving. Three consecutive runs passed with the client confined to one CPU. They reproduced (207, 124) through both the original and the 845×615 resize. The dedicated writer still shares GPUI’s bounded shutdown window.
