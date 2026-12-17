# Finding shared files and rerunning searches

Use the folder button or Ctrl+Shift+F to open the current channel's files. Ctrl+F starts a message search. Change the mode in the search bar to keep your terms. Documents, Spreadsheets, Presentations, Code, Images, Audio, Videos and Archives add repeated extension terms on the server. An explicit `ext:` term works in All files. The file controls follow the server's attachment and search settings.

[File results](file-search.png) show the uploader, conversation, time, size and safe filename. Each file keeps its ID. **Show in context** resolves the original post on the server, including its thread. Search uses the account time zone and returns a page of 20 entries when the server honors pagination. Archived results and server history limits have separate indicators. A removed post drops all its file rows. A failed page can be retried.

Open Queries to change team scope or name a search. Message searches preserve the MatterLeast preference key and format. File searches use their own preference category and include the type filter. A preference key fits Mattermost's 32-character limit. The current team's saved queries and all-team queries appear above the channel list. Ctrl+K also matches them by name. [Recent](search-history.png) keeps the last 20 distinct searches inside the encrypted account workspace. Remove one with the cross or clear the whole history independently of saved queries.

Run `scripts/isolated-test scripts/check-search` under Xvfb at 1280×900. The script uploads a text file from a second account and observes real server requests through the local test relay. It verifies filtering, preview, scope, switching result types, named queries, changing to Recent, sidebar keyboard activation and preference removal. It compares unread counts before and after the jump and checks delivery in the source conversation. The core suite exercises invalid metadata, paging, a server-disabled capability, duplicate IDs, live deletion and preference synchronization. Testing of server-side document extraction, restricted deployments and Windows interaction remains open.

## Filters and suggestions

Press Ctrl+Space in the search box or use the filter button. Quotes group an exact phrase. A leading minus excludes a word or filter. A trailing asterisk matches a word prefix.

- Use `from:` for authors and [`in:` or `channel:`](search-channel.png) for conversations. Start the channel value with @ to narrow results to direct and group messages. Choose a specific team to use these lists.
- Use `on:`, `before:` and `after:` with YYYY-MM-DD or the [calendar](search-calendar.png). Backspace into a date to adjust it. Today, Yesterday and A week ago use the current account’s time zone when available.
- For files, type [`ext:`](search-extensions.png) to complete an extension.
- Use the arrow keys, Page Up, Page Down or mouse wheel. Click, Tab or Enter selects a suggestion. Ctrl+Enter searches exactly as typed and Esc dismisses suggestions. A completion changes the filter at the cursor and keeps the remaining words.
- [Result highlights](search-highlight.png) follow the last submitted message query as you edit the next one. Filters and negative terms are omitted. The original post text stays intact.

The Linux Xvfb check `scripts/check-search-filters` uses real Preview suggestions and search endpoints. It checks case and whitespace, a delayed response, direct messages, calendar selection and reopening, combined date filters, file extensions and matching text in rendered Markdown. Core tests cover UTF-8 edits, phrases, permissions implied by the team response, excluded and malformed options, wildcard matching and changing result types. Windows interaction still needs verification.
