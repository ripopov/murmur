# Two-factor authentication and terms

Open [Account security](security.md) with Ctrl+Alt+S. Choose **Sign-in details** with Alt+4. If the server allows an authenticator for this sign-in method, press Ctrl+M or select **Set up**.

1. Scan the QR code in your authenticator. Use **Show setup key** or Ctrl+K to enter it manually. Keep both private.
2. Enter the current six-digit code and press Enter. Wait for a new code before signing in again. Mattermost can reject a code it has already accepted.
3. To stop using the authenticator, choose **Remove** and confirm. A server that requires two-factor authentication offers **Reset** instead. This signs you out so you can set up the replacement when you return.

Murmur also checks enrollment and updated terms when resuming an account. Required setup precedes opening chat history. Escape cancels sign-in. Use Page Up and Page Down to review long terms. Ctrl+Enter accepts. Alt+D declines and signs out. If the server publishes a new version while you are reading, review it and make your choice again.

## Verification

Run the Linux desktop build with a disposable [Preview server](../../README.md#verification) started with `-e MM_SERVICESETTINGS_ENABLEMULTIFACTORAUTHENTICATION=true`. Install `python3-pyotp` alongside the existing desktop test dependencies.

```sh
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-mfa
```

The test uses the real enrollment, verification, login and removal endpoints. PyOTP acts as a separate authenticator. It checks QR presentation by counting light pixels in memory. No QR image, key or code is saved as test evidence.

A loopback service supplies the licensed policy, terms documents and acceptance responses. It simulates a revision during review and a failed submission. The test observes the request sequence, verifies the restored session stays outside the workspace until acceptance, posts a message, resets the authenticator and declines terms on a new login. Core tests cover external identity providers, guests, bots, stale account choices, reacceptance intervals, unavailable QR images and disabled settings.

Verification against a real licensed server, a physical authenticator and Windows interaction remains open.
