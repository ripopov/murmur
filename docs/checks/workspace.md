# Desktop workspace

![Murmur at 1440 × 862 on Wayland with window controls and a docked thread](workspace.png)

**Auto** uses the standard workspace when at least 1180 × 600 logical pixels are available. The global search, activity, mentions, saved messages, settings and profile stay above the two conversations. The left filter narrows the channel list. Ctrl+F searches posts. A docked thread has its own draft and send button.

Click the gear, choose **Appearance**, then use the workspace button to cycle through Auto, Standard and Compact. Alt+W cycles the same control and Ctrl+Enter saves the choice for your account. Ctrl+Alt+L switches between the standard and compact layouts outside settings. Standard falls back to compact below 860 × 600 or when the sidebar no longer fits. Saved window positions take precedence over the initial size.

The second row of the standard composer adjusts to the pane width. **Aa** shows or hides common formatting controls. The ellipsis or Ctrl+Up opens all tools, including paste options and send key settings. Ctrl+Down closes the extra row. The eye or Ctrl+Shift+P previews Markdown. An empty composer shows the voice recorder when available, and entering text enables Send.

## Window controls

Use the title bar to drag the main window, a detached thread or a media player. Double-click to maximize and restore. Windows uses native caption hit testing. On Linux the compositor can supply its own frame. Where it delegates the frame to Murmur, GPUI Kit displays the desktop's button layout and provides the resize handles. Full-screen media keeps its own exit control.

The main window's Close button follows the account's keep-running preference when the tray is available. You can always quit through the account menu.

## Regression checks

- `scripts/check-workspace` uses the real local Mattermost server. It edits both drafts, formats a reply by mouse, resizes through both layouts, and checks each post's channel and thread using the API. It then verifies search text across a resize and checks the account preference and unsent draft after relaunch.
- `scripts/check-desktop-chat` drives the native app on Linux and Windows against an isolated loopback service. It changes layouts in Appearance, sends from the two-row editor, checks the exact outgoing payload and returns to compact mode through the top-right menu.
- `scripts/check-chrome` runs Murmur under a nested Wayland compositor and exercises the visible title bar, a drag, edge resize, maximize and restore, minimize and return, and Close. On Windows, `scripts/check-desktop-chat` verifies the caption hit targets, drives the native controls and checks close to tray and explicit Quit.
