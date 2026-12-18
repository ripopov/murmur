# Remaining desktop work

This snapshot covers [03838f6](https://github.com/ripopov/murmur/tree/03838f6) on 18 December 2026. For later changes see [MatterLeast](../../PARITY.md), the [official client comparisons](README.md) and [workflow notes](../checks). Run `scripts/remaining > remaining.tsv` from the repository root for the current searchable list.

There were **3,222 open and 655 partial checks** at this revision. The total includes 1,201 MatterLeast, 282 desktop, 2,389 web and five manual checks. A single feature often has several cases and can appear under multiple references. Some working features still need verification on a second platform or server configuration.

Since that snapshot, [portable builds](../checks/portable.md) provide a Windows ZIP, Linux AppImage and tarball. Version 0.1.2 improves [chat image detail](../checks/files.md#image-gallery), sign-in diagnostics and [browser recovery](../checks/signin.md). Version 0.1.1 adds [bundled certificate trust, account-specific HTTP sessions, live connection recovery and polling](../checks/transport.md), plus [sign-in diagnostics and server editing](../checks/signin.md). The [workspace](../checks/workspace.md) and [composer](../checks/composer.md) checks cover the new desktop layout, window controls, rich paste and GIF support. See [measurements](../benchmarks/README.md) for the current performance gaps.

## Implementation gaps at the snapshot

Area | Remaining work
---|---
Account and server settings | MFA recovery and provider switching, remaining onboarding, privacy, server certificates and managed settings
Teams and channels | Team icon, complete guest and member controls, paged discovery, drag and drop, remaining permission and invitation cases, channel moderation and user directory
Writing | Rich clipboard cases, more autocomplete sources and formatting controls, GIF provider where supported
Message content | Reporting, translation display, classification warnings and policy-driven visibility
Search | Deeper paging, archived and cross-team cases
Files | File sharing, resumable downloads, further document formats and extraction, and system menu integration
Display and language | Interface translations, time formats, timezone, emoji defaults and animation controls
Desktop integration | Native menus, startup controls, shortcuts, remaining notification actions and per-thread settings, diagnostics and log export, help links
Optional MatterLeast build | Local opt-in thread agent, its permissions, cancellation, resumption and standard input/output bridge
Migration and release | Import copies of MatterLeast profiles, preserve drafts and settings, account mapping, reauthentication, interrupted import and rollback. Build Windows installer, portable ZIP and updates plus Linux DEB, RPM and AppImage. Validate stable and nightly distribution.

## Implemented workflows that still need comparison or broader testing

Area | Available in Murmur | Further checks
---|---|---
[Sign-in](../checks/signin.md) | Server discovery, password and token login, [MFA challenge, enrollment and terms](../checks/mfa.md), provider selection, browser return links, registration, recovery and reauthentication | External identity providers, enterprise VPN and certificate configurations, account conflicts, sign-out cleanup and permissions on both platforms
[Account security](../checks/security.md) | Username, email and password changes, active sessions, access history, OAuth disconnect and [personal access tokens](../checks/tokens.md) | Email delivery, external providers, profile locks and Windows interaction
[Groups](../checks/groups.md) | Custom groups, membership, directory search, archive, restoration, mentions and batch invitations | Licensed deployments, directory synchronization, large groups and guest limits
[Workspaces](../checks/workspaces.md) and [tabs](../checks/navigation.md) | Profiles, overlapping views, combined sidebar, navigation history, tabs, [docked and detached threads](../checks/threads.md), restart restoration | Multiple monitors, narrow and automatic layouts, concurrent panes, large profiles, keyboard and accessibility
[Teams](../checks/teams.md) and [channels](../checks/manage.md) | Team directory and creation, joining, invite review, details, roles and membership, privacy changes, leave, archive, restoration and conversion | More role schemes, guest and directory-managed cases, membership churn and external changes
[Appearance](../checks/appearance.md) | Local palettes, chat backgrounds, fonts and sizes, system mode, Mattermost presets, all 23 colors, four code themes, per-team overrides and live synchronization | Screen readers, Windows with a live web session, multi-monitor scaling and the full settings dialog across languages
[Sidebar](../checks/sidebar.md) and [Activity](../checks/activity.md) | Categories, filters, favorites, mute, close and reopen DMs, Personal, mentions, unread across accounts, scoped bulk read | Large organizations, live order changes, draft and read races, hidden rows and merges
[Search](../checks/search.md) and [bookmarks](../checks/bookmarks.md) | Team and all-team queries, named and recent queries, files by type, filter suggestions, date picker, result highlights, Saved, pins, jump to post, link and file bookmarks | Live updates, result paging, keyboard overflow, licensed bookmark server
[History](../checks/read.md) and [signals](../checks/signals.md) | Virtual list, context jumps, read checkpoints, mark unread, follow, typing and idle presence | Deep gaps, stable anchors under deletion and reconnect, controlled prefetch, large histories and concurrent clients
[People](../checks/profiles.md) and [notifications](../checks/notifications.md) | Profile editing, pictures, status, account, channel and device alerts, keyword rules, sounds and [tray controls](../checks/tray.md) | OS-specific integrations, multi-account delivery, privacy, profile and status refresh
[Messaging](../checks/composer.md) and [spelling](../checks/spelling.md) | Offline dictionaries and corrections, member and group autocomplete, Markdown, highlighted code, commands, reactions, classic and bubble layouts, encrypted drafts, sync conflicts, scheduling, priority, reminders, edits, quotes and forwarding | Remaining Markdown cases, multi-message selection, server restrictions, draft transfers, ambiguous delivery, licensed schedules and acknowledgements
[Interactive messages](../checks/integration.md) | Cards, fields, actions, searchable choices, Markdown images, preview controls, nested forms, validation and uploads | Production callbacks, failure recovery, server formats and keyboard interaction
[Protected messages](../checks/burn.md) | Restricted previews, storage safeguards, temporary editor, consent, reveal, countdown and manual destruction | Licensed server behavior, policy and permission changes, concurrent recipients and offline expiry
[Attachments](../checks/files.md) and [playback](../checks/playback.md) | Native picker, drop and paste, progress, cancel and retry, image grids and gallery, [document previews](../checks/documents.md), audio, video, voice recording, [managed and batch downloads](../checks/downloads.md), reuse and external application handoff | Unusual documents, installed viewers, device changes, server policies and Windows interaction

## Release evidence still required

- Compare channel switching, unread discovery, replies, sharing and draft recovery using the same accounts and data on each applicable client. Record steps, time, mistakes and screenshots.
- Run the happy paths and recovery cases on Windows and Linux. Include keyboard-only and screen-reader testing, resizing and mouse navigation, multiple languages and real device performance.
- Validate gated workflows on real licensed and free servers. The scheduling, bookmark, group, OAuth, mandatory terms and disappearing-message tests currently use local substitutes for gated or external API responses. Integration tests simulate external callbacks.
- Repeat startup, memory, scroll and reconnect measurements. Verify the 40% budget and bounded history under sustained use. The original default Linux GPU configuration exceeded the memory target.
- Complete clean-install, upgrade, migration, rollback and uninstall tests. Verify release artifacts, compatibility documentation and license notices.

See [current scope exceptions](../../goal.md#current-scope-exceptions) for the deferred work.
