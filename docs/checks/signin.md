# Account access

See [certificate trust](transport.md#certificate-trust) for the extra certificates in the standard desktop builds, their scope and how to opt out when building from source.

Enter your server address and press Tab or Enter. Murmur adds HTTPS when you enter a hostname. Include any path used by your installation. The server name, available providers, directory login label and password rules come from its public configuration.

Use **Options** (**Ctrl+Alt+O**) when adding an account to give the server a display name of up to 64 characters. This name is local to Murmur. Turn off **Remember sign-in on this device** to keep the session token in memory until you quit. Disconnecting still allows a reconnect during the same run. Encrypted drafts and settings can remain on the device. Sign out on shared machines.

![Server name and session options](login-options.png)

Prefer HTTPS. On a legacy HTTP server, anyone who can read the connection can see passwords, session tokens and messages. Outside localhost, Murmur asks for permission before contacting that exact address. Changing the address, disconnecting or restarting requires fresh confirmation. A saved HTTPS account cannot switch to HTTP. Browser sign-in and recovery require HTTPS outside localhost.

Choose **Password** for an email address, username or directory login. The field above the password is your sign-in identifier. Use the same one as on the website. Murmur trims spaces around that identifier, preserves its capitalization for directory servers and leaves your entire password unchanged. If the server requires a second factor, enter the current code. A rejected code leaves the password available for a retry. Switching methods or editing the server clears secrets. **Access token** uses a token directly and checks the account identity with the server. You can enter a username or email as a local hint for later password sign-in. This hint stays out of the token request. Use Escape to go back.

If sign-in fails, read the message under the form. **Copy sign-in error** copies the displayed text for a support request. Certificate failures include the TLS verifier's reason. A Mattermost rejection includes its public message, HTTP status and error ID, plus the request ID if supplied. Some servers intentionally give the same answer for a wrong username and a wrong password. Gateway HTML and private server diagnostics stay hidden. Murmur redacts submitted secrets and limits diagnostic length. Review the text before sharing it because it can still include hostnames or account information.

A server with SSO enabled [can return the same HTTP 401 error](https://github.com/mattermost/mattermost/blob/v12.2.0/server/channels/api4/user.go#L1977-L2019) for several different causes. The ID ending in `invalid_credentials_sso` does not tell you whether this account needs SSO. Try a single password sign-in on the same server in a private browser window. An existing web session does not test the password. If that also fails, give your administrator the time, time zone and request ID so they can check the account and directory logs. Avoid repeated attempts that might lock the account.

![Second factor after a rejected password and retry](mfa.png)

Select a provider to sign in through the browser. When Murmur handles Mattermost links, the browser can open the original window directly. Otherwise paste the complete desktop return link into Murmur. Treat it as a credential. The server, installation path and one-time challenge must match the attempt in this window. A guest can request a sign-in link on servers that offer guest links.

Use the copy button next to the provider to open a private browser or a different work profile. **Retry SSO** creates a fresh link. On supported providers you can enter your work email to suggest an identity. This field is optional. Only enter an email you want to send to that provider. **Choose SSO on website** opens the server’s own sign-in page with a fresh desktop challenge. Select a provider there. A password entered on that page signs in the browser only. To enter a password in Murmur, use **Use password**.

A signed Mattermost error page can be pasted into the return field. Murmur verifies the server, installation path and signature before showing the public message. The error page cannot sign anyone in. A browser error such as “Unable to save the account” that also occurs directly on the website needs investigation by the server administrator. Share the displayed diagnostic only after reviewing it. Keep the full address, cookies, codes and tokens private.

![Signed server error and browser recovery choices](browser-recovery.png)

For password recovery, select **Forgot password?**. Your server may provide its own reset site. Otherwise request an email or choose **I already have a link**. Paste the complete link or its code and enter the new password twice. **Verify email** follows the same steps without changing the password.

![Reset form with confirmation check](password-reset.png)

If your server allows registration, enter your email, username and password. Include the invitation if your server requires it. Review any linked terms before continuing.

![Account registration and consent](registration.png)

## Registering desktop links

On Linux, install the executable as `murmur` in your desktop session’s executable search path. Copy [the launcher](../../packaging/linux/io.github.ripopov.Murmur.desktop) to `~/.local/share/applications/`. To choose Murmur for `mattermost://` links, run `xdg-mime default io.github.ripopov.Murmur.desktop x-scheme-handler/mattermost`. Choose your previous handler again in desktop settings to switch back.

On Windows, run [Register-Murmur.ps1](../../packaging/windows/Register-Murmur.ps1) with `-Executable` and the full path of `murmur.exe`. Select Murmur for the Mattermost protocol in Default apps. Use `-Unregister` to remove Murmur from that list. Registering the application leaves the existing default unchanged.

![A provider in the server sign-in form](providers.png)

## MatterLeast compatibility

The comparison uses [MatterLeast's login dialog](https://github.com/Ri0n/matterleast/blob/6fd92b2a6d8bdaa8fbe12bdb578dc5c0cc43bfa2/sources/login/LoginDialog.cpp) and [authentication backend](https://github.com/Ri0n/matterleast/blob/6fd92b2a6d8bdaa8fbe12bdb578dc5c0cc43bfa2/sources/backend/Backend.cpp). Both clients use the password form for directory sign-in and a separate personal token mode. A side-by-side Linux run with MatterLeast a6ca36e7 and Murmur used one loopback service and synthetic inputs. Both sent the same trimmed, mixed-case identifier and the exact Unicode password including spaces to the login endpoint without old cookies. Both validated a token with an authenticated `GET /users/me` and the session cookie. The clients share the desktop request profile. Murmur appends its version to the user agent. In Murmur the token form's identifier is optional.

Murmur also supports browser sign-in and MFA challenges. The connection checks use disposable accounts. A production directory, identity provider or account policy can still respond differently.

## Verification

Run the following command after the [local test setup](../../README.md#verification).

```sh
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-login
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-login-options
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-login-http
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-sso
```

The Linux test uses keyboard navigation and a disposable Mattermost Preview server with email registration enabled. It checks access-token isolation, authentication failure, retry, a repeated MFA challenge, the confirmation and consent guards, creating a user and posting as the signed-in user. A loopback proxy supplies the email endpoints, site terms and MFA challenge. The registration, login and post go to Preview. The smoke and Activity tests exercise additional accounts and restart recovery. Core tests in `core/src/auth/tests.rs` check provider URL construction, origin and replay rejection, site restrictions, guest links and gateway responses. Live email, external identity providers, actual MFA enrollment and Windows UI coverage remain separate checks.

The options test checks temporary connection and disconnection, a clean restart, a personal token with a local hint, a display name change and a second restart. The HTTP test uses a second loopback address to exercise the remote-server rules. It checks keyboard consent, changes of port, restart, the connect shortcut and explicit reconnection with the saved token.

The SSO test intercepts the external browser request in a temporary home. It checks a signed browser error, the copied diagnostic, an explicit email hint, provider selection on the website and an OpenID response with a simulated token exchange. GIO launches the packaged desktop entry to send the response to the first process. The test verifies a real post and rejects a different server, wrong challenge, canceled attempt and replay. No system handler preferences change during the test.

An additional Linux run used Mattermost Preview 12.2.0 with its GitLab OAuth code, a local test provider and a proxy advertising that provider. A controlled database rejection on the disposable server produced a signed account creation failure before any desktop exchange. Murmur verified the signed error, rejected a stale return, then exchanged a new grant for an existing test identity. Separate runs used Chromium to choose a provider on the website, and the native password form after the browser error. Each path ended with a post verified on the test server. This does not establish the cause of an error on another installation.

## Navigation from a link

With the protocol handler installed, open a `mattermost://` channel, direct conversation, permalink or thread link. You can also launch `murmur mattermost://chat.example.com/studio/channels/design` from a terminal. Links in chat use the same routing for known HTTP and HTTPS server addresses. Unrelated web pages open in the system browser.

Murmur prefers the configured server address over a server-provided alias. For accounts on the same server, membership in the linked team and the active account guide selection. An existing DM is recognized by the username, even if the display name differs. A link to an unjoined channel opens discovery, where you can choose to join. Unknown desktop targets do not create an account.

![Following a permalink from a different account](cross-server.png)

`scripts/check-links` starts two accounts under different server addresses on Linux. It verifies channel, DM and thread posts, returning to a draft through a permalink, switching accounts from a link inside a message, and routing during restart. It checks user ID, channel ID, thread root and unread counts on Mattermost. The inactive address goes offline before restart. The previously selected channel retains its unread message. Windows checks for these interactions remain open.

## Expired sessions and recovery

Murmur checks the current identity on window activation, after authentication failures and periodically. A failed network request or an unrecognized gateway response keeps the saved login available. An expired session or changed identity closes the workspace and asks you to sign in again on the saved server. Murmur checks the immutable user ID before opening your data. You can also add a separate account. During startup Murmur retries a saved session after 1.5, 4, 15, 30 and 60 seconds, then every two minutes. This includes gateway login pages, proxy errors and transport failures. A verified Mattermost session rejection stops the retries. Entering credentials or pressing Escape also stops them. Select **Retry saved session** to try again immediately. Murmur never resubmits passwords or one-time codes automatically.

![Recovery after confirmed session expiry](reauthenticate.png)

**Forget account** removes the saved login after confirmation. The encrypted draft store stays on this device. **Sign out** removes the saved session and requests server logout for sessions created by Murmur. Personal tokens and credentials of uncertain origin from earlier builds are removed locally. Revoke them on the server if you need to invalidate them elsewhere. A failed server logout can leave a session active on the server.

- `scripts/check-session` injects a gateway error, revokes a real test session, tries a different user, checks draft recovery and verifies remote logout after restart.
- `scripts/check-restore` delays a successful response past cancellation, retries, restores a draft and checks that a second login for the same account leaves the first workspace intact.
- Core tests check vault generations, malformed credentials, temporary failures, separate tokens, wrong users and server changes. A single worker owns the encrypted writer through the final snapshot. Earlier credential entries migrate on a successful login.

## Disconnect and change servers

1. Open **Account → Connection settings** (**Ctrl+Alt+W**). Click **Disconnect** or press **Ctrl+Shift+D** in that panel. Murmur closes the workspace and stops its network requests. Other accounts stay online. The server session remains valid and the saved account stays disconnected after restarting.
2. Select **Connect** (**Ctrl+Alt+C**) to use the saved session. To change only the display name in the account strip, open **Manage workspaces** (**Ctrl+Shift+L**) and edit the alias.
3. If an installation has moved, choose **Edit server** (**Ctrl+Alt+E**) while disconnected. Verify the destination before typing credentials. This also lets you switch between a username and email on the same server. The server user ID is read-only and can be copied. An account saved by an earlier release needs one successful connection to record this ID.
4. Sign in with a fresh password, personal token or browser grant. Murmur never forwards the previous saved token to the proposed endpoint. **Cancel edit** or **Esc** returns to the previous account. A different user ID, duplicate account, downgrade from HTTPS or failed vault update leaves the original credential in place.

After a successful change, Murmur reuses the same encrypted drafts, local files and workspace memberships. The previous token is replaced locally. If the old server remains accessible, review its active sessions separately. Use **Add account** when the new server is a different installation.

`scripts/check-servers` runs the desktop against two loopback addresses for a disposable Mattermost Preview installation. It verifies disconnection through a restart, cancellation, credential isolation, rejection of a different user, changing both address and login, and restoring an unsent draft through a second restart. `scripts/check-desktop-chat` checks saved-token sign-in and posting after an explicit Quit on both desktop platforms.
