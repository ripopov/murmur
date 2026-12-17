# Finding, joining and creating teams

Open **Find or create a team** in the team menu or press Ctrl+Shift+J. The picker opens automatically for an account with no teams. The active username and server stay visible. Escape returns without joining. An active picker prevents the conversation underneath from being marked read.

- Alt+1 opens the [team directory](team-directory.png). Search by name and press Enter. Joined teams include invite-only teams. Open a joined team or select Join on an open team. F5 reloads the directory. Pages contain up to 40 directory entries before filtering.
- Alt+2 opens the [invitation review](team-invite.png). Paste the URL or ID and press Enter. A regular link resolves the team through Mattermost. Email tokens have no public preview. Check the original invitation before accepting. Only the current server and installation path are accepted. Ctrl+S or **Accept invitation** confirms the reviewed invitation. Credentials and pasted links are excluded from the workspace snapshot.
- Alt+3 opens [team creation](team-creation.png). The address is suggested from the display name and can be overridden. Pick invite only or open membership and press Ctrl+S. The server decides whether the account can create teams.

Open team settings with Ctrl+Alt+I to copy a link or confirm replacement. Replacing a link invalidates the previous one. The menu follows the invitation ID exposed by the server.

Run `scripts/isolated-test scripts/check-teams` in Xvfb at 1280×900. It creates a team, cancels and then confirms invitation replacement, reviews an invitation before joining, joins an open team from search and sends a recovered draft only after returning to the first team. The local core suite uses Preview for team creation, discovery, enrollment and rejection of the old link. Fixtures check cross-server and account isolation, token handling, restricted directories, invalid responses and reserved names. Remaining checks include Windows interaction, real emailed links, domain restrictions and deployments that generate anonymous addresses.
