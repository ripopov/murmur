# Workspaces and accounts

Press **Ctrl+Shift+L** or choose the workspace icon in account settings to organize accounts on this device. The switcher at the right of the account strip also opens this editor. Names and aliases are local. They do not change the server address, login name or Mattermost profile.

- **All accounts** includes every saved account. Add an account here, then choose which profiles and views it belongs to.
- **Profile** controls which sessions connect. Switching profiles releases excluded sessions without logging them out of Mattermost. The footer shows how many connections would change.
- **View** controls which of the profile’s accounts appear in the strip and Activity. Hidden accounts stay connected and can notify you. Their unread count appears on the switcher. A notification from a hidden account takes you to the profile’s inclusive view.
- Use the arrows to reorder entries. Every profile and view needs a name and at least one account. **Esc** discards the staged changes. **Ctrl+Enter** saves and switches.
- Use **Ctrl+1** through **Ctrl+9** to focus a visible account or **Ctrl+Alt+Page Up/Down** to cycle. Tabs, history and reading positions belong to the view. A conversation’s draft belongs to the account, even if you open it through another view.

![Two connected sessions, only one visible in Design review](workspaces.png)

![A separate profile with one disconnected account](profiles.png)

## Verification

Run the following on Linux with the disposable server and desktop test dependencies used in CI.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-workspaces
```

The check signs in two synthetic users on the same host. A loopback proxy records when real WebSocket connections open and close, without inspecting the frames. It checks canceled edits, an empty profile, keyboard account selection, a filtered view, an exclusive connection profile, restart, the identity and channel of each posted draft, and restoration of the previous view after the exclusive account signs out. The fixture exercises matching remote channel IDs across both logins.

Shared-model tests cover overlapping membership, rejected identities, view-local histories, encrypted catalog integrity and removal of dormant navigation on access loss. The Linux smoke, session, Activity, tray and link checks cover other entry points. Windows compilation and the window smoke check run in CI. Equivalent interactive Windows workspace checks remain open.

## Combined sidebar

When a view has multiple accounts, the sidebar groups channels by account. Expand or collapse an account or category by clicking its heading. Use the arrow on another account to switch to it. **Ctrl+Alt+L** or the layers button toggles between this list and the active account’s regular sidebar, where you can edit its server categories. The team, Saved, Mentions, Drafts, Personal and Threads controls belong to the selected account. Unread filtering and the channel picker cover the combined list.

![Two account groups showing the same channel IDs and different unread counts](combined-accounts.png)

DMs and group messages in the ordinary Direct messages category appear together with an account label. Use the button in the heading to sort by name or recent activity. Conversations you put in Favorites or a custom category stay under that account. The selected ordering, collapsed branches and separate-sidebar preference are local to the view.

![Combined direct messages with their source logins](combined-direct.png)

`scripts/check-combined` verified two synthetic logins in the same team under Xvfb. It checked the user and channel IDs of posts made via a cross-account click, Alt+Up, name search and the separate sidebar. It also checked a context-menu favorite against both users’ category lists and confirmed that the menu left the active conversation unchanged. The shared-core tests cover identical IDs, unloaded sources, custom groups, Personal, view-specific sorting and removal of stale expansion settings.
