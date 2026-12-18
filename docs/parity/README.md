# Mattermost client comparisons

Read alongside [MatterLeast](../../PARITY.md). These scenario indexes are work queues. Each entry identifies a concrete check in the pinned source by path and line. The short topic or case ID helps locate it. Use the referenced setup, action and expected result when exercising Murmur. No upstream result counts as a Murmur pass.
[Remaining feature inventory](remaining.md) groups implementation gaps by workflow. Export the current active rows with `scripts/remaining > remaining.tsv` from the repository root.

Index | Source at comparison | Platform | License reference
---|---|---|---
[Desktop](desktop.tsv) | [6.5.0-develop.1](https://github.com/mattermost/desktop/tree/25f2b979d37529f6be28243c695977ad3a8eec62) | D, Linux and Windows | LICENSE.txt, Apache 2.0
[Web](web.tsv) | [12.2.0](https://github.com/mattermost/mattermost/tree/e365ec74159c51a710616bf4bd9f0563b7a9be78) | D+A for shared workflows | LICENSE.txt, see enterprise terms separately
[Archived mobile index](android.tsv) | [2.47.0](https://github.com/mattermost/mattermost-mobile/tree/ce77056192824f1478652139bec587bd1e69e253) | A, deferred Android ARM64 | LICENSE.txt, Apache 2.0

Base comparisons use the [local Preview setup](../../README.md#verification), Mattermost 12.2.0, database search, no paid license, open signup, synthetic accounts, no configured identity provider or external push service. Record overrides for each run, including server version, license tier and any feature flags. Test both available and unavailable states for gated capabilities. Prerequisites inferred from suite names are provisional, so check the individual case before assigning evidence. Android, Calls, plugin-only cases, administration, integration management and specialized enterprise configuration are [deferred](../../goal.md#current-scope-exceptions) and excluded from active totals. Other rows are open until reviewed. Use partial for a verified subset and pass only when every applicable assertion has matching evidence. Document inapplicable platform cases and approved exceptions separately.

Run `scripts/index-reference /path/to/desktop /path/to/mattermost` at these revisions to rebuild the indexes. This extracts individually named scenarios from desktop e2e, web Cypress and Playwright. The archived Android index is preserved separately. Shared D+A rows apply to desktop only in the active export. Inline parameter expansions share a row. The index omits platform-only macOS, iPad and iOS folders. Generated test cases and behaviors without an upstream test require manual review. Check [the official end user guide](https://docs.mattermost.com/end-user-guide/end-user-guide-index) alongside the code, especially for integrations. Keep later revisions separate.

## Additional capabilities to verify

Behavior | Reference | Platform | Requires | Status | Evidence
---|---|---|---|---|---
Desktop browser sign-in callback | webapp/channels/src/components/desktop_auth_token.tsx | D | SSO | partial | [Linux browser and protocol checks](../checks/signin.md#verification), scripts/check-sso. Windows return and enterprise providers remain unverified.
Biometric unlock | app/screens/settings | A | local authentication policy | deferred | Android deferred, 2026-12-17
Notification reply with the app backgrounded | app/screens/in_app_notification | A | push | deferred | Android deferred, 2026-12-17
Channel bookmarks and file links | webapp/channels/src/components/channel_bookmarks | D+A | bookmarks | open | —
Burn after reading | webapp/channels/src/components/burn_on_read | D+A | licensed feature | open | —
Post translation | webapp/channels/src/components/show_translation_modal | D+A | translation | open | —
Agent thread actions | detox/e2e/test/products/agents | D+A | Agents | deferred | Scope decision, 2026-12-17
Recaps | webapp/channels/src/components/recaps | D | recaps | deferred | Scope decision, 2026-12-17
Playbook runs | api/playbooks | D+A | Playbooks | deferred | Scope decision, 2026-12-17
Product navigation and Boards | webapp/channels/src/components/product_rail | D | product plugin | deferred | Scope decision, 2026-12-17
Upload and configure a server plugin | webapp/channels/src/components/plugin_marketplace | D | admin and plugins | deferred | Scope decision, 2026-12-17
Classified channel policy | webapp/channels/src/components/channel_attributes | D+A | attribute-based access | deferred | Enterprise configuration, 2026-12-17
Team administration | webapp/channels/src/components/team_settings | D | team admin | open | —
Server administration | webapp/channels/src/components/admin_console | D | admin | deferred | Server administration, 2026-12-17


## Scope of mixed cases

Only the management portion of a mixed case is deferred. For example, a server administrator may enable a restriction in System Console during test setup. The client must still respect that restriction, update permissions, withhold inaccessible data and display any applicable warning. Test the user-facing assertions even when the configuration case is deferred. Existing webhook messages, commands, interactive dialogs, bot conversations, authorization prompts and sign-in remain in scope. Use the [current exceptions](../../goal.md#current-scope-exceptions) when reviewing new scenarios.
