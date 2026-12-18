# Managing teams and channels

Ctrl+Shift+I opens [channel details](channel-details.png). Ctrl+Alt+I opens team settings. Both are also available from the conversation title and team switcher. Edit a channel display name independently from its address. Preview Markdown in the header before saving. Ctrl+S updates only fields that changed. If another client changed one of those fields, the [conflict message](channel-conflict.png) leaves local text available to copy. F5 discards the edits and fetches current values. This protects changes visible during the server read before saving. The server patch API does not provide an atomic compare and swap.

The [members list](channel-members.png) fetches 40 users per page and resolves roles in a batch. Use Ctrl+F and Enter to search beyond the current page. Refine searches that reach the server limit. Add people searches the team for channel invitations and the server for team invitations. The server validates permissions on each change. Guests cannot be promoted. A confirmation precedes changes of role, removal, leaving, privacy changes, archiving, restoration and converting a group to a private channel. Escape cancels a confirmation, then returns to the conversation. Team settings lists archived channels.

Run `scripts/isolated-test scripts/check-manage` inside Xvfb at 1280×900. It edits a team and channel, checks the server, introduces a conflicting edit through a second client, reloads, finds a member, cancels and then confirms promotion, removes the member and adds them again. `core/src/manage/tests.rs` exercises both membership scopes against Mattermost Preview, including privacy, archive, browse, restore and leave. Fixtures cover group conversion requests, malformed identities and denied writes. The workspace test checks local thread and channel eviction while retaining unsent text.

Remaining checks include Windows interaction, custom roles on licensed deployments, legacy server support and live group conversion across teams.

## Live changes

`scripts/check-access` uses two real users and a loopback relay. It holds a channel list from before a removal until after the removal event, checks navigation away from the closed settings panel and confirms there is no second history request for the removed channel. An invitation from the second user restores access. Only the original conversation receives the unsent draft, exactly once. The test removes and re-adds the reader to the team as well. This runs on Linux with the same Xvfb setup as the management test.

Reconnecting refreshes the account's teams and channels. Losing access invalidates older directory requests, removes cached posts and reading positions and clears the affected views. The local draft text stays on the device. Older workspace snapshots without team associations discard the cached timeline and reload from the server. These changes do not revoke copies a user previously saved outside the client.

## Inviting multiple people

Choose **Select** to [keep people from different searches](invite-selection.png) in the same selection. Remove a name with its cross, clear the whole list, or press Ctrl+Enter to send invitations in batches of up to 32. **Add** remains a shortcut for one person. The client looks up the assigned system, team and channel roles before presenting actions. Missing or incomplete permission data disables administrative controls. An administrator badge alone grants no permission.

The client checks permissions and the roster again on each submission. Verified successes and existing members leave the selection. [Retry selected](invite-retry.png) operates only on the remaining people. Hover over a name for the reason. A connection failure or rate limit stops further attempts in that batch. The next check catches a membership created even if the original response could not be verified.

`scripts/check-invite` uses real role and membership APIs and a relay that denies one person once. It checks the final roster, each recipient’s request count and repeated role checks. Core tests include grants from custom roles, missing assignments, deletion, a changed identity, a malformed success, loss of permission on retry, rate limiting, and the same user selected twice.

## Invite a group

When the server supports [user groups](groups.md), search Add people for a name or [@mention](group-invite.png). An exact handle opens the preview. For a partial match, use **Review members**. Hover over the count to see names. Each page shows who is already present and how many people are outside the team. Select eligible people on each page and [review the selection](group-picked.png) before pressing Ctrl+Enter. Overlapping groups and individuals are deduplicated.

Each batch checks membership and permissions again. Stop after a batch to retain the remaining selection, or retry after a partial failure. The server also handles `/invite @group` when enabled.

`scripts/check-group-invite` opens User groups first, searches by handle, selects the eligible members of a group and checks both real memberships after submitting. It also checks the scope and text of the slash command. The licensed lookup and command are simulated locally. Preview handles authentication, team and channel membership, search, permissions and writes. The shared tests cover overlapping groups, pagination, stopping, partial retry and directory failures.

## Team icons

Open team settings with Ctrl+Alt+I. With permission to manage the team, use Ctrl+U or drop a PNG, JPEG or BMP onto [Team icon](team-icon.png). Murmur uses the existing image crate to apply orientation, crop the center square and prepare a 128 × 128 PNG. Source files are limited to 16 MiB and the server's maximum upload size. Ctrl+Enter or **Use icon** uploads the preview. Escape discards it. Ctrl+Shift+Delete asks to remove the icon, Ctrl+Enter confirms and Escape cancels. These changes are independent of unsaved text in the team form.

The authenticated team list supplies the picture version. The sidebar, directory and settings share a cache of up to 64 images per account. Version updates and revoked membership invalidate pending image loads. An upload or removal checks the current version before writing. Like team field edits, this detects earlier changes but the server offers no atomic guard against simultaneous writes.

`scripts/check-team-icon` covers malformed files, drag and drop, cancellation, a changed source, an intervening update by another client, preservation of unsaved details, remote upload and removal in both the sidebar and the open settings panel. Set `MURMUR_TEST_PORTAL=1` to exercise the Linux file picker as well. The core live-server test verifies admin writes, member reads and a denied member deletion. These checks use Mattermost Preview with disposable accounts. Windows UI verification remains open.

## Inviting members and guests by email

Press Ctrl+Alt+I, then Ctrl+E, or open **Email invitations** in team settings. Only available invitation types appear. Choose a member (Alt+1), guest (Alt+2), or guest with a sign-in link (Alt+3). Guests require a channel and a server with guest access. Each private channel requires its own access check. Group-managed teams and channels are excluded.

Enter addresses (Ctrl+L), filter channels (Ctrl+F), toggle the first match with Enter and write an optional message (Ctrl+M). Ctrl+Enter [reviews the recipients, channels and message](email-review.png). Escape returns to the draft. Ctrl+S submits the reviewed invitation. Murmur checks permissions again just before submission. The server decides whether to accept the addresses and deliver the messages.

[Results](email-results.png) distinguish acceptance by the server, refusal and a missing or ambiguous receipt. Ctrl+R brings only declined addresses back to the editor. Check unconfirmed invitations before resending. Ctrl+N starts a new invitation. Closing the panel discards the draft and results.

The core uses `email_address` 0.3.0 with default features disabled for address parsing. Its MIT or Apache-2.0 terms are compatible with this project. The parser adds no transitive dependencies to the locked build. The client deduplicates normalized addresses and leaves server-specific domain and account restrictions to Mattermost.

Run `scripts/isolated-test scripts/check-email` in Xvfb at 1280×900. The relay uses local Preview teams, accounts and channel membership. It supplies guest configuration, entitlement and permission changes and captures all invitation requests without sending email. The test checks editing, keyboard focus, invalid input, address normalization, retries, sign-in links and loss of permission. Real email receipt, existing guests on a licensed server, domain policy and Windows interaction still need verification.

## Guest and bot identification

Guest and bot labels use Mattermost account roles. In [direct messages](guest-direct.png) they appear by the conversation title, in the sidebar and next to the sender. [Group conversations](guest-group.png) label individual participants. Equal display names also show usernames. [Profile cards](guest-profile.png), mentions, People results and [member lists](guest-members.png) retain the role. The member list uses both account and membership information and omits the admin action for guests.

Ctrl+K gives an exact username or direct-message display name priority over a partial group conversation match in the same section. Recency and the selected sorting mode still decide equal matches.

Run `scripts/isolated-test scripts/check-guests` in Xvfb at 1280×900. It overlays a guest identity on Preview responses and exercises the real direct, group, profile, members, mentions and people flows. Automated checks measure the rendered role chips and verify the roster and mention requests. The group and mention text were also inspected in the running app. This test does not grant guest permissions or verify licensed-server behavior. The core suite checks duplicate display names, extra or missing members, stale memberships, mismatched channels and exact DM search ordering.

## Viewing people and checking membership

Open **Members** or **Add people** from channel or team details. Rosters use the same avatars and presence as the conversation. The first line includes the current custom status. System administrators retain their account badge separately from their team or channel role. The server role check runs again before changing a role or removing someone.

Click an avatar or press Ctrl+P on a filtered list to open the [first matching profile](member-profile.png). Escape or **Back to list** returns to the same selection and filter. Changes to a person's custom status update both the card and the underlying [selection](member-selection.png). **Send a message** opens a direct conversation.

An Add people search asks for nonmembers and existing members separately. [Already joined people](member-joined.png) remain visible without an Add button. A membership found by the second lookup overrides an earlier candidate result. The client also checks current membership before sending a batch.

`scripts/check-member-profile` uses real Preview accounts and a loopback observer. It updates a custom status from the second session while the card is visible, checks the rendered change and the retained selection, then verifies one membership request and opens the updated entry by keyboard. Core tests cover both scopes, conflicting responses, hidden permissions, wrong or deleted memberships, and roles that changed after review. Windows interaction and custom schemes still need comparison.
