# Remaining client features

This is a review of [389b06e](https://github.com/ripopov/murmur/tree/389b06e) on 17 December 2026 after the [scope changes](../../goal.md#current-scope-exceptions). Subsequent work is tracked in the [MatterLeast checklist](../../PARITY.md) and [official client comparisons](README.md). These lists include edge cases, settings, server capabilities and failure paths. Run `scripts/remaining > remaining.tsv` for the current searchable list with source, reference path, platform, prerequisites, status and evidence.

The snapshot has 4,617 checks awaiting full evidence across the reference clients. The same feature appears in several suites, and a working feature can have untested cases. There are 1,307 MatterLeast checks, 282 desktop, 2,418 web, 603 Android and seven additional manual checks. Review the user-facing part of mixed cases even when the administration steps are deferred.

## Missing workflows

Area | Features still to implement
---|---
Account access | Browser sign-in and return links, SSO providers and server redirects, new account and invitation flows, first-run onboarding, email verification, password reset and change, MFA enrollment and recovery, terms acceptance, session expiry and reauthentication, connected app authorization
Server management on the device | Add, rename, reorder, edit, remove and clear local servers, per-server aliases, preauthentication secrets, custom certificates, certificate trust prompts, managed configuration, launch via deep link and route a link to the correct account
Workspaces | Named combinations of accounts, separate and combined views, central navigation tabs, duplicate and close tab, back and forward history, docked resizable thread panes and detached windows, reopening and lazy layout recovery
Teams | Create, join, invite, edit, leave, team details and icon, team member and role controls, guest workflows and permitted team settings
Channels | Rename, edit header, purpose and address, invite or remove members, role controls, ownership changes, leave, archive, browse archives, unarchive, convert privacy or group messages, manage visibility and hidden DMs
Groups and identity | Custom user group editor, membership, group mentions, user directory and profile recovery, automatic activity and idle presence
Destinations | Canonical Personal self-chat, Recent Mentions, combined Activity across accounts, filtering and grouping by conversation and followed thread, scoped bulk read, counters on hidden or collapsed rows and the tray
Finding messages | Search result paging, file search, recent searches, modifier suggestions and date controls, direct activation of favorite searches from the sidebar, channel bookmarks for links and files
Live conversation | Send and receive typing activity, unread and follow state across independent panes, read and delivery receipts when supplied by the server, notification preferences per thread
Message composition | Spell checking, language and custom dictionaries, rich clipboard and attachment paste, enhanced autocomplete including group mentions, GIF provider where supported, rich-text editing and formatting shortcuts still missing from the toolbar
Message display | Interactive buttons, menus, forms and dialogs, rich attachments and blocks from existing bots and webhooks, post actions for reporting content, protected or disappearing messages, handling redacted files, translation display, classification warnings and policy-driven visibility
Files | Drop and paste files, image grids, gallery with zoom and navigation, richer image and document previews, audio and video playback, voice recording and playback, open in another app and share
Transfers | Progress, cancellation, safe recovery, download manager, remembered locations, managed budget and crash cleanup, authenticated local reuse and file search
Notifications | Desktop system notifications, tray actions, flash and badge aggregation, sound settings, channel and keyword rules, followed-thread alerts, mobile push and delivery with the process stopped, action buttons, background reply and tap to reveal
Preferences | Full settings screens, account and server preferences, clock and time-zone controls, interface translations, custom and system-following color schemes, backgrounds, fonts and type sizes, emoji defaults and animation, cache and network limits
Desktop shell | Native menus, taskbar and tray lifecycle, restoring window placement, system startup, platform shortcuts, safe external protocol handling, diagnostics, log export and help links
Android | Mobile server switching and settings, system picker and share intents, notification channels and actions, biometric protection, managed and additional-CA builds, mobile lifecycle and navigation behavior
Optional MatterLeast build | Local opt-in thread agent, its permissions, cancellation, resumption and standard input/output bridge. This is separate from the deferred server plugins.
Migration | Import a copy of existing MatterLeast profiles, preserve unsent drafts and settings, handle account mapping and reauthentication, interrupted import, retry and rollback
Distribution | Windows installer, portable ZIP and verified updater, Linux DEB, RPM and AppImage, signed Android release APK, stable and nightly channels, upgrade, rollback and uninstall coverage

## Existing workflows with remaining work

Area | Working baseline | Remaining work
---|---|---
Session and privacy | Password, token, MFA challenge, simultaneous account tabs, vault and Android Keystore, encrypted snapshots | Locked vault and revoked token recovery, duplicate and conflicting accounts, complete offline cache policy and erasure checks
Sidebar | Team switching, public and private channel creation, DMs and groups, category operations, filters, mute, favorites | Paged discovery, drag and drop, predictive filtering, cross-team navigation, incremental membership and avatar loading, preferences shared across devices
History and threads | Virtual list, bounded windows, context jumps, read checkpoints, mark unread, follow and unread threads | Deep sparse gaps, stable anchors under deletion and reconnect, controlled prefetch, large histories, read state across concurrent clients and lazy restoration of multiple conversations
Search | Team and all-team queries, named queries, Saved, pins, jump to post | End-to-end result paging, cross-team and archived origins, live removals, stale search rejection, empty and error recovery
People | Basic profile editing, photos, availability and timed custom status | Full account settings, privacy, user cards, avatars and status refresh, email, notification keywords and profile fields
Writing and reading | Markdown preview, highlighted code, mentions, commands, emoji, reactions, classic and bubble layouts | Remaining Markdown and link cases, multi-message selection, edit and delete restrictions, rich previews, emoji presentation, accessibility and shortcut coverage
Drafts and delivery | Encrypted local drafts, sync and conflict choice, scheduled editor, priority, reminders, quotes and forwarding | Offline upload failures, attachment drafts across devices, ambiguous delivery, update races, attachment forwarding, complete schedule and acknowledgement interactions
Attachments | Local file queue, upload, limited preview and desktop Save as | Multi-file failure and retry, size and permission errors, mobile transfer controls, gallery and managed downloads
Mobile backend | Custom GPUI Android surface, basic touch and IME, restart and foreground WebSocket notification smoke | Full IME composition, touch sizing, back behavior, rotation, accessibility, power management and background operation

## Verification still required

- Compare channel switching, unread discovery, replying, sharing and draft recovery using the same accounts and data on each applicable client. Record steps, time, mistakes and screenshots.
- Run the happy paths and recovery cases on Windows, Linux and physical Android ARM64. Include keyboard-only and screen-reader testing, resize and touch layouts, multiple languages and real device performance.
- Validate gated workflows on real licensed and free servers. Scheduled-post tests at this revision use a simulated scheduling API. Validate identity providers, push delivery and permitted server extensions where available.
- Repeat startup, memory, scroll and reconnect measurements. Verify the 40% budget and bounded history under sustained use. The original default Linux GPU configuration exceeded the memory target.
- Complete clean-install, upgrade, migration, rollback and uninstall tests. Verify the release artifacts, compatibility documentation and license notices.

Calls, plugins, System Console and enterprise administration, integration management and specialized enterprise configuration remain deferred. Ordinary chat, use of existing integrations, access control and protection of restricted content remain required.
