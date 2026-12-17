# Conversation tabs

![Pinned Design, Launch, Engineering and a thread in GPUI Kit](tabs.png)

Click a conversation to use the current tab. To keep it open, select **Pin tab** in the tab menu or press **Ctrl+Alt+P**. When one tab is open the strip disappears and its controls move into the conversation header. Open an existing destination to return to its original tab.

Action | Shortcut
---|---
Open a conversation, thread or collection in its own tab | Ctrl-click, or Ctrl+T followed by a sidebar search and Enter
Open a channel or reply thread in its own tab | Middle-click
Next or previous tab | Ctrl+PgDn or Ctrl+PgUp, Ctrl+Tab or Ctrl+Shift+Tab
Move a tab | Drag it or use Ctrl+Shift+PgUp and Ctrl+Shift+PgDn
Close a tab | Middle-click or Ctrl+W
Reopen a closed destination | Ctrl+Shift+W
Back and forward | Alt+Left and Alt+Right

The tab context menu can close other unpinned tabs or just those to the right. Closing a tab preserves its drafts. Each account stores its own destinations in its encrypted workspace. Conversations share the existing history and draft slots keyed by channel and thread root. Opening Saved, Mentions, Search, Drafts, Scheduled or Threads normally leaves the tabs intact. Ctrl+W on a temporary collection does nothing. Ctrl-click a collection to keep it on the strip. A leading asterisk on a chat tab indicates activity. Thread indicators use the thread's own counts.

## Verification

Run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-tabs` against the disposable server. This exercises the real GPUI Kit tab bar, channel selection, pinning, Saved and the history controls. After closing, reopening and reordering destinations it terminates the client and starts it again. A loopback proxy records history requests, and a second client confirms the three messages and their real channel IDs. The test only permits requests for the active channel during startup.

The Linux manual check also exercised the mouse drag and context menu, a channel draft alongside an independent reply draft and a keyboard cycle through four tabs. `scripts/check-thread` covers followed-thread isolation and reply drafts across relaunch. `scripts/check-access` exercises removal during an in-flight channel refresh. Rust tests in `core/src/navigation/tests.rs` check invalid indices, active identity after reordering, bounded history, distinct channels and thread roots, collection updates, pinning, reopening and removal of revoked destinations across serialization.

The reference contracts are in MatterLeast a6ca36e7 under `docs/navigation-tabs.md`, `docs/navigation-shortcuts.md` and `tests/NavigationTabsModelTest.cpp`. Windows input behavior and the placement of post-relative bookmarks on long histories still need comparison.
