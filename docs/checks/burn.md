# Disappearing messages

Choose the flame next to the composer or press **Ctrl+Alt+R**. On a server that enables Burn on Read with an Enterprise Advanced license, this opens a separate editor for a new top-level message. Attach local files if allowed. **Ctrl+S** sends it. **Escape** discards the private text or cancels an upload before posting starts. Your ordinary draft stays in place. If delivery is uncertain, check the conversation before sending again.

![Separate editor](burn-editor.png)

**Reveal** asks before starting the timer. Choosing **Don’t ask again** applies to this account on this device. Use the shield beside the next concealed message to turn the warning back on. **Hide** closes the content without resetting the countdown. Select a file to preview it inside the card. Text and supported images use the existing bounded decoders. Leaving the conversation or changing accounts closes the opened copy.

![Two concealed posts](burn-concealed.png)

![Consent](burn-consent.png)

![A recipient's countdown](burn-revealed.png)

The trash button deletes the reader’s own revealed copy. For a sender it deletes the post for everyone. Each operation asks for confirmation. The sender sees how many people have opened the post and can copy its link. The server starts the sender’s timer after the last recipient opens it.

![Sender view with an untouched draft](burn-sent.png)

## Data handling

Ordinary post snapshots, search, permalink embeds, notifications and history storage receive a placeholder. Protected content does not go through the normal outbox or cloud drafts. The reader keeps an opened copy in memory, drops it at expiry and releases the GPUI preview asset. The core uses the existing MIT or Apache-2.0 licensed zeroize crate to clear message and preview text buffers on drop. This does not prevent screenshots or guarantee erasure of OS, network or graphics buffers.

## Verification

Run the following with the [local Preview setup](../../README.md) and Linux CI dependencies.

```sh
cargo build --locked
xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-burn
```

The test uses real accounts, a real PNG upload, authenticated file delivery and a real ordinary message. A loopback fixture supplies the license, feature configuration, disappearing posts in channel history, reveal and deletion responses, and protected send acknowledgments. It checks cancel before reveal, remembered consent, no image request while concealed, expiry without a delete request, separate sender and recipient deletes, link copying, and sending the original draft unchanged. Core tests cover both socket payload shapes, stale and duplicate timers, wrong identities, access denial, expired replies, removed license, file restrictions and missing expiry metadata.

The [reference versions](../parity/README.md) include Mattermost 12.2.0. Verification against an actual licensed deployment, separate devices, private and group conversations, and native Windows interaction remains open. Rich private link previews, scheduled disappearing posts and previews of unsupported file formats are also outstanding.
