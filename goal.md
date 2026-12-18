# Murmur

Build Murmur, a complete native Rust rewrite of [MatterLeast](https://github.com/Ri0n/matterleast/tree/a6ca36e7) for Mattermost. Preserve its low resource use, fast navigation and platform-specific workflows. A user should be able to switch to Murmur for their daily work without losing drafts, account separation or functionality.

## Completion mandate

**Do not stop until Murmur has verified parity for every in-scope Mattermost feature on Linux and Windows, preserves MatterLeast-specific workflows, and delivers a better, modern UI and UX.**

At each milestone, report progress and continue directly to the next unmet requirement. A runnable build, passing CI or a completed milestone is an intermediate checkpoint. If a blocker affects one workflow, continue all other available work. Pause only if the user requests it or a concrete blocker prevents all further progress. In that case, document the blocker, what remains and what is needed to resume. Never declare completion while any applicable requirement remains unverified without an explicit user-approved exception.

## Current scope exceptions

Only the Linux and Windows desktop clients are in scope. Android development, device testing, packaging and mobile-only parity checks are deferred. Keep the existing prototype and verification history for future work.

Calls and plugins are deferred at the user’s request. This includes call presentation, media and screen sharing, the plugin SDK and host, bundled plugins, plugin management, signing and migration, and features that require a plugin. Preserve their reference cases as deferred for a future scope change. Exclude them from the active plan and completion checks. Voice messages, file playback, ordinary notifications and standard Mattermost integration APIs remain in scope.

Also defer the following work at the user’s request.

- System Console, enterprise administration, server configuration, provisioning, compliance reporting, policy editors and billing.
- Integration management, including creating or administering bots, OAuth applications, webhooks and custom commands.
- Specialized enterprise workflows for managing attributes, classified channels, retention and translation settings.

Keep normal channel and team controls, sign-in including SSO, use of existing bots and commands, interactive messages, and safe display of protected content. Continue enforcing server restrictions, including access changes and policies on protected messages. An administrative test setup alone does not exclude the resulting user-facing behavior.

Prioritize feature completeness. The accepted performance budget is up to 40% above MatterLeast for comparable resource use and timings on matched workloads.

## Scope and evidence

Cover the full set of user-facing Mattermost client features, including those absent from MatterLeast. Use the official Mattermost desktop and web clients as functional references for their applicable platforms. Record the reference versions, server configuration and license prerequisites for each comparison. The official [Mattermost Desktop](https://github.com/mattermost/desktop) checkout is at `../desktop`.

Also use the sibling checkout at `../matterleast` (baseline `a6ca36e7`) as the read-only reference for MatterLeast features and workflows. Inspect its README, docs, screenshots, source, tests and release workflows. Run the existing client to resolve ambiguities. Track later upstream changes separately. When investigating a suspected functional bug in shared behavior, give the official client’s behavior more weight than MatterLeast’s. Preserve intentional MatterLeast-specific workflows.

Design the GPUI and Kit interface around clear visual hierarchy, readable typography, responsive layouts, accessible controls and efficient mouse and keyboard navigation. Compare common tasks against the reference clients using the same accounts and data. Record task steps, completion times, errors and screenshots for switching conversations, finding unread messages, replying in threads, sharing files and recovering drafts.

Before implementation, create a parity checklist with one row per behavior, reference path, applicable platforms, server prerequisites, status and verification evidence. Include settings, shortcuts, error states and optional builds. Distinguish implemented features from roadmap items. Record discrepancies and obtain agreement before removing scope.

## Technology

- Use stable Rust and Cargo. Build the desktop UI with the latest mutually compatible [GPUI](https://gpui.rs/) and [GPUI Kit](https://gpui-kit.com/). Verify upstream installation instructions at project creation, prefer stable releases, pin any required Git revisions and commit Cargo.lock. Confirm both libraries use the same GPUI source and version.
- Prefer established, well-maintained crates for media, desktop integration and other shared functionality. Check compatibility, licensing and resource cost before adding dependencies. Keep custom code focused on behavior the available crates do not cover.
- Use Kit controls, themes and layout primitives where possible. Use custom GPUI elements for specialized chat rendering. Replace Qt, QML and C++ application code. Isolate native OS and media bindings behind Rust interfaces.
- Keep account state, Mattermost REST and WebSocket handling, synchronization, storage and messaging logic independent of the UI. Scope identifiers, credentials, caches and pending work by account. Keep blocking work off the UI thread.
- Target Linux and Windows desktops. Test native window management, keyboard, mouse, notifications and operating system integration on both.

## Development discipline

- Use a local Mattermost server for development and integration testing.

- Commit frequently throughout each milestone. Give each coherent, verified change a descriptive commit message and keep every commit buildable. Push commits to [ripopov/murmur](https://github.com/ripopov/murmur) regularly and ensure all commits are pushed by the end of every milestone.
- Enforce the strictest practical linting across the workspace. Deny Rust warnings and enable Clippy's all, pedantic, nursery and restriction groups' applicable lints. Select restriction lints individually to avoid conflicting rules. Forbid unsafe code outside audited native bindings. Keep exceptions narrowly scoped and document the reason for each.
- Before committing, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features`. Run incompatible feature sets separately. Enforce the same checks in CI across supported platforms.
- Add tests alongside each behavior change and a regression test for every bug fix. Measure line coverage with `cargo llvm-cov` in CI. Require at least 90% line coverage for the shared Rust core and prevent coverage regressions. Document any exclusions. Exercise UI and platform workflows with integration and smoke tests, including failure and recovery paths.

## Releases

Decide explicitly when to create each GitHub release. Pushes, pull requests and tags may run checks. They must never publish a release automatically. The manually dispatched portable build workflow only prepares and verifies artifacts.

For the 0.1.0 alpha, stabilize the current desktop features and ship installation-free x86-64 packages for Windows (ZIP) and Linux (AppImage and tarball). Supply checksums, usage instructions, license notices and corresponding source. Installers, system packages and automatic updates remain future work.

## Delivery sequence

Each milestone should produce a runnable build with tests. Expand these milestones using the parity checklist.

1. **Prove the stack.** Build a GPUI and Kit window on both desktops. Measure MatterLeast startup, idle memory, scrolling and reconnect behavior on reproducible workloads. Record hardware, datasets and acceptance thresholds.
2. **Complete one conversation.** Sign in to a test server, select a team and channel, load history, send a message and receive live updates. Restore the session after restart. Reconcile optimistic sends, retries and replayed events without duplicate posts.
3. **Make navigation reliable.** Support all authentication modes, multiple accounts and workspaces, public and private channels, direct and group messages, discovery, categories, favorites, sorting, filtering, mute, profiles, presence, custom status and groups. Restore tabs, panes, windows and reading positions lazily.
4. **Preserve history and attention.** Implement sparse virtualized timelines, stable scroll anchors, gap recovery, threads, follow state, independent read markers, unread mode, mentions, Activity, bulk read actions, Personal, Saved and Drafts. Add search and saved queries. Load users, memberships and avatars incrementally.
5. **Complete messaging.** Cover Markdown, highlighted code, spell checking, autocomplete, emoji, reactions, editing, deletion, quoting, forwarding, pins, saved posts, drafts, scheduling, reminders, priority, acknowledgements and server acceptance indicators. Read receipts supplied only by plugins are deferred. Support uploads, downloads, previews, galleries, playback and voice messages.
6. **Finish platform integration.** Reproduce classic and bubble layouts, themes, backgrounds, fonts, translations, keyboard navigation, tray, sounds and notifications.
7. **Ship and migrate.** Use platform credential storage and encrypted local caches and drafts. Test migration on copies of existing profiles, including interrupted imports and rollback. Preserve original data and explain any required reauthentication. Deliver Windows installer, portable ZIP and updates, and Linux DEB, RPM and AppImage packages. Cover stable and nightly distribution.

## Definition of done

- The parity checklist covers both Mattermost and MatterLeast on every target within the current scope. Documented side-by-side workflow tests demonstrate UI and UX improvements on both desktops without sacrificing functionality, accessibility or performance.
- Every applicable checklist row has passing evidence or an explicitly approved exception. A desktop preview alone is an intermediate milestone.
- CI checks formatting, Clippy, unit and integration tests, platform builds and UI smoke tests. Exercise real Mattermost servers with optional capabilities enabled and absent.
- Regression tests cover account isolation, stale responses after switching accounts, reconnect gaps, duplicate events, thread unread counts, pagination during live traffic, draft recovery and credential redaction.
- Repeat baseline measurements under identical conditions. Verify bounded history memory and stable scrolling as history grows. Investigate and resolve material regressions.
- Verify clean install, upgrade, migration, rollback and uninstall on each target. Publish build instructions, user documentation, license notices, compatibility notes and the completed parity checklist. Murmur builds and runs independently of the MatterLeast checkout.
