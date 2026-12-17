# Account security

Choose **Account security** in the account menu, open **Security** on your own profile or press Ctrl+Alt+S. The header shows the selected account and server. Press F5 to refresh or Escape to close.

- **[Sessions](account-sessions.png)** (Alt+1) lists devices by recent activity. Expand a row to compare activity, first login, expiry, OS, browser and session ID. Some clients provide no platform or browser information. The session list does not identify which device is current. Confirming **Sign out** can include this client. Murmur checks the session and prompts you to [sign in again](signin.md) if needed.
- **[Access history](access-history.png)** (Alt+2) shows the action, local timestamp, IP address and session ID. Expand a row to see complete values even on narrow windows. Credentials accepted and Signed in are separate events in Preview.
- **[Connected apps](authorized-apps.png)** (Alt+3) lists authorized OAuth applications. Expand for the website and client ID. Disconnect to revoke access. A new authorization is needed to reconnect.

Use the Up and Down arrows to select a row, Enter to view details and Page Up or Page Down to change pages. Delete opens a confirmation for the selected device or application. Escape cancels. Enter confirms.

## Sign-in details

Choose **[Sign-in details](account-login.png)** or press Alt+4. Account changes apply to the account in the header. Profiles managed by a sign-in provider can be read-only.

- Ctrl+U edits the username. Use 3 to 22 characters. Start with a lowercase letter. Digits, periods, hyphens and underscores are also allowed after the first character. If a [name is taken](rename-conflict.png), correct it and save again.
- Ctrl+E changes the email address. Confirm it and enter your current password. If your server requires verification, use the link sent to the new address.
- Ctrl+M [sets up or removes an authenticator](mfa.md) on supporting servers.
- Ctrl+P changes the password. Enter your current password, choose one that meets your server’s requirements and [enter it again](password-mismatch.png).

Use Tab or Enter to advance through the form, Ctrl+S to submit and Escape to cancel. A rejected request clears the password fields. The server and user ID still identify your drafts and preferences after a rename.

## Personal access tokens

Choose **[Access tokens](tokens.md)** or press Alt+5 to issue, regenerate, disable, enable or revoke your own tokens on supporting accounts.

## Verification

Run the built desktop with `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-security` on the [Preview setup](../../README.md#verification). The Linux test signs in disposable users and checks session IDs against the server. It cancels sign-out, revokes a different device, changes history pages, disconnects a simulated application after a denied request, signs out the current device and sends a message after signing back in. The fixture fills the first page with repeated real audit rows to exercise pagination. The OAuth application, denial and disconnect response are synthetic. Session and login requests use Preview.

Core tests in `core/src/security/tests.rs` check cross-server and cross-user selections, session filtering, missing acknowledgements, untrusted action fields, application identifiers and account-scoped requests. The access panel keeps records in memory until closed. Windows interaction and a real OAuth provider still need verification.

Run `scripts/check-credentials` with the same Xvfb wrapper. This test uses Preview for all updates and reads. It covers duplicate username and email, reserved names, cancellation, short and mismatched passwords, successful changes, a second user’s view of the new username, a fresh login and sending the original draft. Core tests cover profile locks, a stale edit, an incorrect password, pending verification and preserving a replacement login during a late rename. Email delivery and external identity providers need separate verification.
