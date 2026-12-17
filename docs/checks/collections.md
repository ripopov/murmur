# Personal and message collections

Personal opens a standard Mattermost direct conversation with the logged-in user. Murmur creates it on first use and hides a duplicate in server categories. The four local destinations remain ahead of server categories and are excluded from category updates.

The [Recent mentions view](mentions.png) uses the signed-in user's notification keys, optional first name and @username. It excludes @channel, @all and @here, quotes personal keys individually, and sends an OR search across teams. The request keeps the account time zone and terms across pages. Saved follows flagged-post preferences. Opening a collection never enters its posts in the timeline or advances read markers. Use Show in context to return to the originating conversation or thread.

Run `scripts/isolated-test scripts/check-collections` under Xvfb at 1280×900 against the disposable server described in the README. A second session sends a personal mention and a broadcast to Engineering. The test visits Personal, saves the first mention, checks the exact saved ID and unread count over REST, removes the bookmark, opens the result in context, checks its read count and sends there. It reopens Personal by keyboard and verifies that the Design draft survived. Both the default font setup and DejaVu Sans passed on Linux.

The core tests cover duplicate IDs, stale replies to repeated queries, retry, server order, newest-first search, configuration key quoting, a shifted bookmark page, and servers that return a full result set without honoring page size. Collection pages contain 20 results when the endpoint supports pagination. A repeated page terminates pagination. Windows interaction tests and more cross-team cases remain open.

## Filtered mentions

Use Filters to select direct, keyword or available group mentions, a time range, a team and one or more channels. Select a different team to clear the channel selections. Use Apply, remove individual chips, or select Mentions again to restore the initial search. An empty set of matching keys returns no results without issuing a broad search.

`scripts/check-mentions` uses two teams with two participants each. The loopback observer forwards real requests and records the search parameters. The test selects a [team, channel, type and date](mention-filters.png), removes the team, checks that the channel selection also clears, resets, opens a hit from the other team and posts to its actual destination. The free Preview instance lacks user groups. Separate core fixtures exercise group membership including archived and unmentionable groups, permission failure, time zone boundaries and keyword collisions with modifiers. Pop-out panels remain open work.
