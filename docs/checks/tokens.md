# Personal access tokens

Open [Account security](security.md) with Ctrl+Alt+S. Choose **[Access tokens](token-list.png)** or press Alt+5. This tab appears only if your server enables personal tokens and your account has the corresponding role.

## Issuing a token

1. Choose **[Create token](token-create.png)** or press Ctrl+N. Give it a description that identifies the application.
2. Select an expiry. Alt+1 through Alt+6 choose no expiry, 7 days, 30 days, 90 days, one year or a custom date. If your server limits token lifetimes, unavailable choices are hidden. The expiry uses the end of the selected local day, capped at the maximum duration.
3. Press Ctrl+S to review. Enter confirms issuance. Escape returns to the form.
4. Save the secret now. Ctrl+R reveals or hides it. Ctrl+C copies it. Clipboard managers may retain a copy. Choose **Done** or press Escape to return to the list. The secret cannot be retrieved after leaving this screen.

## Changing a token

Select a row with Up or Down and expand with Enter. The token ID identifies the record. It cannot be used as the secret.

- **[Regenerate](token-rotate.png)** (Ctrl+R) lets you select a new expiry. Once confirmed, replace the previous secret in applications that use it.
- **Disable** or **Enable** (Ctrl+D) changes access temporarily. A disabled token must be enabled before regeneration.
- **Revoke** (Delete) removes access permanently after confirmation.

Verify the account and server before making changes. Press F5 to refresh if a request fails or another device changes the token. If issuance is uncertain, check for a new token and revoke it before retrying.

## Verification

Run the built Linux desktop against a fresh loopback [Preview](../../README.md#verification) instance with `-e MM_SERVICESETTINGS_ENABLEUSERACCESSTOKENS=true`. Run this check first so its disposable user receives the server’s initial owner role. On a reused test server, `MURMUR_TEST_ADMIN` can name an existing administrator created with the disposable scenario credentials. The check grants the personal token role to its new user only.

```sh
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-tokens
```

The check uses Preview for issuance, authentication, rotation, disable, enable and revocation. A loopback service supplies a 30-day limit during regeneration and denies the first revocation. The test checks the calendar by mouse, a missing date, keyboard review, cancellation, copied credentials and server rejection of each invalidated credential. The screenshots use a disposable account and exclude the secret view.

Core tests in `core/src/security/tests/tokens.rs` cover expiry, the maximum duration across daylight saving time, stale records, mixed accounts and malformed or denied responses. Windows interaction and a server-enforced maximum still require verification.
