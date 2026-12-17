# User groups

Open **User groups** from the team menu or press Ctrl+Shift+G. Choose All groups, My groups or Archived with Alt+1, Alt+2 or Alt+3. Use Ctrl+F to find a group by name or @mention and F5 to refresh. Choose View to copy a mention, search members, or manage a custom group. Directory groups respect centrally managed membership.

[Directory](groups.png) · [Members](group-members.png) · [Archived group](group-archived.png)

## Changes

- Ctrl+N creates a group with you selected. Search by name or username to add people. Remove chips to deselect people. Ctrl+S submits the form.
- Ctrl+E edits a group. The client sends changed fields only. It keeps entries intact after [a conflicting mention](group-conflict.png) and checks for changes by other editors before writing.
- Join and leave use your current account. Remove, leave, archive, restore and discarding unsaved changes require confirmation. Press Escape to cancel or go back.
- Actions depend on server capabilities and the current account’s roles. A second permission check covers changes between opening a form and submitting it. Returning a different group or omitting a requested member leaves the operation unconfirmed.

## Verification

Run the built desktop with `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-groups` against the disposable Preview server described in the README. This creates a fresh account and exercises the GPUI controls, including correcting a duplicate name, editing, search, add, cancel and confirm removal, leave, join, archive, locate and restore. The Linux screenshots use synthetic accounts.

The loopback fixture in `scripts/group_server.py` supplies the licensed capability and group APIs. It delegates authentication, permissions and user search to Preview and filters user search by fixture membership. Core tests in `core/src/groups/tests.rs` cover responses, authorization, conflicts and recovery. Windows interaction and a real licensed server still need verification. See [composer checks](composer.md) for mentions.
