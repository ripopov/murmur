# Finding a channel

Press **Ctrl+Shift+B**, click **+** beside Channels or choose **Browse all channels** from the quick picker. The browser starts with public channels for the selected team. The list shows the display name, joined state, available member count and purpose.

![Public channel browser](channel-browser.png)

- **Alt+1** shows all types, **Alt+2** public, **Alt+3** private and **Alt+4** archived. **Alt+J** toggles hiding joined channels. **Alt+A** includes archived results in the current type. The two toggles are saved with the account.
- **Ctrl+F** focuses search. Public searches run on the server after a short pause. Display-name matches take priority over address matches. Joined private channels and loaded archived pages are filtered locally. Clear the query to return to the cached list. Use **Load more** for additional pages.
- Move with **↑**, **↓**, **Page Up** and **Page Down**. **Enter**, a double click or the row action opens a joined channel, joins an eligible public channel or shows archived details. The server checks membership and permissions.
- **F5** reloads. **Ctrl+R** retries a failed read. A failed page leaves earlier results available. A rejected join or creation requires another explicit submission.

![Failed page with previously loaded rows](browse-retry.png)

## Creating a channel

Choose **Create channel** or press **Ctrl+N** in the browser. Enter a display name and review the suggested address. Tab to override the address or add a purpose. Choose Public or Private with the buttons or **Alt+P**. Use **Ctrl+Enter** to submit or **Esc** to cancel. A rejected submission keeps your entries available for correction.

![Private channel with an address and purpose](create-channel.png)

## Checks

On Linux, `scripts/isolated-test scripts/check-discovery` exercises a 57-channel fixture against Mattermost Preview. A local relay rejects the second page once, then rejects the first join and creation attempts. The check verifies recovery, search and clearing, explicit retries, cancellation, private channel creation and archived details. It passed with both Noto and DejaVu. The core tests in `core/src/discover/tests.rs` cover out-of-order pagination, search retirement, validation and live server responses.

Read-only archived history, additional policy configurations and interactive Windows checks remain separate verification work.
