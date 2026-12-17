# Account security

Choose **Account security** in the account menu, open **Security** on your own profile or press Ctrl+Alt+S. The header shows the selected account and server. Press F5 to refresh or Escape to close.

- **[Sessions](account-sessions.png)** (Alt+1) lists devices by recent activity. Expand a row to compare activity, first login, expiry, OS, browser and session ID. Some clients provide no platform or browser information. The session list does not identify which device is current. Confirming **Sign out** can include this client. Murmur checks the session and prompts you to [sign in again](signin.md) if needed.
- **[Access history](access-history.png)** (Alt+2) shows the action, local timestamp, IP address and session ID. Expand a row to see complete values even on narrow windows. Credentials accepted and Signed in are separate events in Preview.
- **[Connected apps](authorized-apps.png)** (Alt+3) lists authorized OAuth applications. Expand for the website and client ID. Disconnect to revoke access. A new authorization is needed to reconnect.

Use the Up and Down arrows to select a row, Enter to view details and Page Up or Page Down to change pages. Delete opens a confirmation for the selected device or application. Escape cancels. Enter confirms.

## Verification

Run the built desktop with `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-security` on the [Preview setup](../../README.md#verification). The Linux test signs in disposable users and checks session IDs against the server. It cancels sign-out, revokes a different device, changes history pages, disconnects a simulated application after a denied request, signs out the current device and sends a message after signing back in. The fixture fills the first page with repeated real audit rows to exercise pagination. The OAuth application, denial and disconnect response are synthetic. Session and login requests use Preview.

Core tests in `core/src/security/tests.rs` check cross-server and cross-user selections, session filtering, missing acknowledgements, untrusted action fields, application identifiers and account-scoped requests. The access panel keeps records in memory until closed. Windows interaction and a real OAuth provider still need verification.
