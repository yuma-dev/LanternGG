# Player cards

Implemented in desktop 0.13.0; redesigned in 0.14.0 and 0.15.0. The desktop shows a compact roster rail above the main content and opens one full card on hover. The **Players** Tab overlay shows every card at once, selected automatically during the loading screen. Champion select shows visible teammates; the game roster adds opponents. The existing build modules are available under **Build**.

## Card design and interaction (0.15.0)

- **Desktop rail.** Each player is one small row: their chosen summoner icon with the picked champion as a corner badge, their name, win rate and KDA, and a party mark when one applies. Hovering or focusing a row opens the full card as a floating panel anchored to it, flipped above the row when there is no space below. The panel stays open while the pointer is inside it, so its own hover details remain reachable. Escape and blur close it.
- **Overlay.** The overlay draws no panel behind the roster; each card carries its own surface and shadow so gameplay stays visible between them. Nothing outside a card draws a shadow.
- **No section chrome.** There is no title bar, queue label, legend or collapse control in either place. The `YOUR TEAM` and `OPPONENTS` rules are the only framing; a refresh control sits at the end of the first rule and only when the desktop owns the scan. Cards carry no provenance footer either, since every stat row already names its source on hover.
- **Card.** Champion loading artwork fills the upper half behind a light top scrim and a fade into the card surface. The centre holds the player's summoner icon, ringed in the team accent, with the picked champion and champion mastery as corner badges. Below it: name, rank and level, then win rate and KDA as the two headline numbers, average K/D/A, evidence pills, and a labelled stat list. The stat list sinks to the bottom, so cards in a row share a height and their lists line up.
- **Stat list.** Damage per minute, kill share, games on the picked champion, most seen augment and most frequent past teammate each show their value outright. Rows only appear when the value exists; the hover adds sample context, not the number itself.
- Party marks are a coloured glyph whose dot arrangement carries the group size (pair, triangle, diamond, pentagon) next to a Duo/Trio/Squad/Five stack label. Matching colours identify members of one historical group, independently of the team accent. Hover or focus reveals the members and evidence and dims everyone outside the group. These are clues, never confirmed current parties. Unmarked players are not declared solo.
- Group marks require observed shared teams; overlapping pairs never manufacture a trio. Colors are deterministic for unchanged membership and distinct among displayed groups. Larger observed groups take precedence over their pair subsets.
- Pills describe measured evidence (comfort pick, damage, KDA, participation, etc.). Every metric, pill and stat row exposes its source and sample size on hover or keyboard focus. Hover text is kept to one or two short sentences.
- The physical/magic/true damage split was removed from the card in 0.15.0: the sampled ratio tracks the games played rather than the champion in front of the player, so it read as noise. `Stats.damageTypes` is still computed and still requires records with all three components.
- No made-up autofill, gankability, summoner spell or performance labels.
- Small desktop windows use horizontal roster scrolling; the overlay has bounded vertical scrolling when both teams cannot fit. Reduced-motion settings disable decorative transitions.

### Identity fields

`player_roster()` returns `profileIconId` and `summonerLevel` straight from the summoner record the roster resolution already reads, so the summoner icon needs no second lookup and works in the overlay without the Data Dragon manifest. The icon URL is derived from a champion square-icon URL already in hand. Absent or zero values stay null and the card falls back to the champion icon.

### Loading-screen integration

The main window remains the sole scan coordinator. It publishes debounced display snapshots through `publish_player_cards`; native code keeps a bounded latest snapshot and emits it to the overlay. The overlay subscribes before reading the cached snapshot and ignores older revisions. It never starts another roster/history scan. Snapshots contain display data, not access tokens or raw match records.

In 0.14.4, cards are hidden in the idle lobby before queueing. Matchmaking and ready check can show the visible queue party. Tab renders Players independently of champion/build detection as soon as the existing native tracker finds the League game window. Releasing Tab removes the panel and its interaction rectangles. Once the local Live Client game clock becomes positive, Players is deselected once in favor of Build. Players remains clickable, and subsequent clock updates do not override manual reopening. A new loading session resets this rule. Selecting Build preserves the previous draggable modules. A transient empty `GameStart` roster retains champion-select teammates until the full roster arrives; account changes and end-of-game clearing still apply.

### Preview and validation

Run `npm run preview:player-cards` and visit `http://127.0.0.1:1421/tests/player-cards/preview.html`. **Desktop cards** shows the roster rail and its hover panel; **Loading / Tab demo** lets you hold Tab to reveal the overlay. **Pin preview for inspection** keeps it visible for mouse inspection, and `?mode=loading&pin=1` opens straight into that state for a screenshot pass. This browser demo uses explicitly synthetic data and does not exercise the Windows game hook.

Browser review verified ten champion images, party hover evidence, group highlighting, desktop and compact overlay layouts. The 1080p roster fits the native panel; smaller heights scroll. Automated checks cover damage availability/deduplication, non-transitive group markers, source precedence, and empty loading handoff retention. The Windows native loading-screen interaction still needs a live check in a subsequent match; the preceding live SGP validation remains recorded below.

## Ownership and files

- `src-tauri/src/player_cards.rs`: native roster discovery, account scope, SGP authentication, paging, validation, normalization and bounded memory cache.
- `src/lib/player-cards/scan-client.ts`: TypeScript port of the supplied homeserver JavaScript reader; streaming UTF-8, NDJSON buffering, abort, final-line and completion checks.
- `src/lib/player-cards/state.svelte.ts`: roster polling, generation cancellation, independent source progress, fair page scheduling and worker dispatch.
- `analysis.ts` / `analysis.worker.ts`: metric-aware local analysis outside the UI thread.
- `reducer.ts`: replace server snapshots, enforce sequence/scan identity and select a display source.
- `src/lib/components/PlayerCards.svelte`: cards, source/date/sample labels, progress/errors, historical relationships and comparisons.

## Roster and identities

Poll without overlap: 500 ms after each response during champion select, one second during loading/gameplay, three seconds otherwise. Identity, region and phase calls run concurrently; the lockfile path is cached for five seconds while credentials are reread on every connection. Read visible queued-party members, `myTeam` during champion select, and gameflow `teamOne` / `teamTwo` in progress. Omit absent and zero identities; never attempt to reveal anonymous opponents. Client-facing PUUIDs are stable card IDs across lobby/full-roster and champion changes. Resolve each visible identity through the existing LCU summoner service and verify the returned PUUID. Keep Riot ID and client PUUID separately; retain the public PUUID in the server `player.identity` snapshot rather than substituting it into an SGP URL.

Scope caches to the current client port, platform and logged-in PUUID. Reset them on account change or disconnect. Native discovery uses the running League process; if its path is unavailable, consult `%ProgramData%/Riot Games/RiotClientInstalls.json`, verify `LeagueClient.exe`, and require an active lockfile PID. This handles the League UI process closing during a match.

## Native IPC

`player_roster()` returns `{scope, platform, phase, queueId, players}`. Each player is `{id, clientPuuid, riotId, teamId, championId, isSelf}`. A closed client returns an empty roster; the coordinator retains a labeled last-visible roster so its already submitted public scan can finish, while interrupting further local pages. Repeated transient read failures stop the active scan and mark partial work interrupted; recovery starts a new generation.

`player_history_page({scope, clientPuuid, startIndex, count})` accepts only currently visible targets in the active account scope and the bounded pages `(0,20)` and `(20,10)`. It returns `{matches, consumed, rejected, cached, fetchedAt}`. Errors are explicit strings, never successful empty-history responses.

The normalized contract is defined in `src/lib/player-cards/types.ts`: queue, platform/game identity, timestamp quality, duration, provenance and every participant. Missing metrics and outcomes remain null. Wrong queue, missing/duplicate identities, absent target/game ID, invalid timestamp units, unreasonable durations and oversized pages are rejected. Remakes and games shorter than 300 seconds are excluded from performance statistics.

## Local SGP transport

The native process reads `/entitlements/v1/token` via loopback LCU Basic authentication. Only its `accessToken` is sent as Bearer auth to the allowlisted EUW SGP host:

```text
https://euc1-red.pp.sgp.pvp.net/match-history-query/v1/products/lol/player/{clientPuuid}/SUMMARY?startIndex=0&count=20&tag=q_2400
```

TLS relaxation is limited to the LCU loopback client. SGP validates TLS and disallows redirects. Tokens never enter IPC, public requests, logs, fixtures or persistent storage. Public scan requests contain Riot IDs, stable correlation IDs and current roster metadata, not League credentials.

At most three native page requests run simultaneously. Every visible player gets their first page before any second page starts. The second index is 20 only after a full raw first page of 20 entries, regardless of accepted-match count. Empty/short pages and pages with no new IDs stop that player; rejections/repeats and transport failures retain partial data and are shown as partial. The sample target is 30; no endless backfill.

Page cache TTL is 75 seconds, at most 100 native entries plus 100 frontend promise entries. Pending frontend promises are shared by overlapping roster generations; stale consumers cannot update current UI, but a bounded already-started native read may finish into cache. No obsolete generation schedules further pages. Native and frontend page caches invalidate when leaving a match, so the next lobby fetch includes newly available history. This first version intentionally uses process memory rather than introducing a second persistent match database; it stores normalized gameplay only.

401 refreshes the LCU token once and retries once. Network/5xx get one bounded retry; 403/404 are explicit unavailable states. 429 applies the numeric Retry-After cooldown across native requests and renderer scheduling (60 seconds if absent/unrecognized); no automatic retry storm. LCU reads time out after five seconds and SGP requests after fifteen seconds.

## Public stream

POST one roster to `https://lantern.yuma-homeserver.online/api/match/scan` with JSON content and `Accept: application/x-ndjson`. Use `platform`, `mode: mayhem`, `depth: standard`, `matchCount: 30`, `timelineMatches: 0`, `includeChallenges: true`, and visible `players: [{id, riotId, teamId, championId?}]`. The endpoint already reuses overlapping server work. Do not upload local matches: no supported upload endpoint exists.

Every event has `scanId`, increasing `sequence`, `type`, `at`; player events have `playerId`. Payload fields are top-level. Store profile/rank/mastery/current mastery/insights/error/complete events independently. Replace insights, relations and comparisons, including disappeared pills. Preserve section errors alongside useful sections. Accepted stream version must be 1; unknown future event types are retained or ignored without interpretation. EOF without `complete` is an interruption. HTTP/stream errors preserve received sections. A ten-minute deadline prevents indefinite loading.

Generation checks apply to server events, local page replies and worker revisions. Champion/roster changes cancel the prior public scan and start a new full-roster request. Public completion does not end local work and vice versa.

## Analysis and source selection

Validated local Mayhem samples take display precedence over public Mayhem statistics. Rank, level, mastery and public history stay public. A zero-game public update never removes a local sample. Unfiltered `recent` or Arena/ARAM aggregates never substitute for Mayhem. Sources are not added together. Completed local matches are deduplicated by platform plus match ID across players and retained across roster revisions within their cache lifetime.

Per player, compute up to the 30 newest eligible observed local matches. KDA is `(sum kills + sum assists) / max(1, sum deaths)`. Wins use known outcomes; each metric has its own eligible sample count. Damage/min uses total known damage over the matching durations. Kill participation and damage share require a complete ten-person Mayhem scoreboard and all five relevant teammates' metrics. Augments count once per game; these are occurrence counts, not augment win rates. Resolved names use the existing Mayhem catalog and unknown IDs remain IDs.

Historical teammate pairs count unique same-side games and UTC dates. Groups of 3 to 5 require at least two actual matches containing the whole subset on one side; pair chains cannot create a trio. Frequent partners outside the current roster are retained. Old partners on opposite current teams are labeled previous teammates. No evidence sets confirmed party membership. The UI suppresses redundant smaller groups when a larger group has all their evidence, but the analyzer retains each evidence set.

Roster leaders use the same local queue/source and metric, require two players with at least five known metric samples, retain ties, state the number compared, and stay provisional while local reads continue. These are sampled statistics, not skill rankings or win predictions. Separate public findings are labeled historical and reference their cards' public sample dates.

## Validation on 2026-09-09

While the user was in a live EUW queue-2400 match:

- Discovered the active LCU despite `LeagueClientUx` being absent; resolved all ten visible players.
- Production native test fetched two pages each for self and another visible player: 30 unique matches each, zero rejected records, all ten participants retained. Measured roughly 976 ms and 926 ms respectively for two pages in that run; immediate cache reads succeeded. These are observations, not latency guarantees.
- Separate first-page probes returned 20 games each in roughly 786/793 ms. Real fields are `games[].json`, numeric `gameId`, `platformId: EUW1`, `queueId: 2400`, `gameMode: KIWI`, seconds `gameDuration`, epoch-ms timestamps and ten participant rows.
- Independently compared latest SGP records against each target's LCU match history. Game IDs, duration, K/D/A, result and damage agree. Self's latest sampled Morgana match was 10/6/44 with 81,658 damage and a loss; the other sampled Mordekaiser match was 11/22/24 with a loss.
- Saved allowlisted gameplay projections as `tests/player-cards/sgp-live-sanitized.json`, replacing identities and game IDs. No credentials or unrelated participant metadata were saved. These fixtures validate the native adapter and support default EUW enablement.
- After the user finished the game, the client reported `EndOfGame` and SGP already contained the just-finished Singed match (23/14/43, loss, ten participants). The roster contract deliberately clears active cards outside lobby/selection/game phases.
- The desktop's ported streaming reader completed a live public scan including profile, ranked, mastery, challenges, insights, relations and comparisons. Browser fixture checks covered ten cards, null metrics, partial errors, separately dated Arena disclosure, collapse/expand, and the 980-pixel minimum window width.

Commands:

```sh
npm run test:player-cards
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml player_cards --lib
# Explicit live test only while a visible EUW roster exists:
cargo test --manifest-path src-tauri/Cargo.toml live_roster_and_sgp --lib -- --ignored --nocapture
# Explicit capture/LCU parity test (PowerShell 7; overwrites the sanitized fixture):
pwsh -File tests/player-cards/capture-live.ps1
# Synthetic browser preview, no League or homeserver calls:
npm run preview:player-cards
```

JavaScript tests use Node's TypeScript stripping (Node 22.18+ or the tested Node 25). They cover fragmented UTF-8/NDJSON, completion/error handling, snapshot replacement, source precedence, duplicate matches, missing metrics, short games/remakes, cross-platform identity, renamed players, ties, thresholds, historical opponents and no invented trios. Coordinator tests compile the real Svelte state module with mocked transports to cover five-to-ten-player expansion, stable IDs/champion changes, in-flight sharing, fair pagination, obsolete server/worker replies, partial failures, account changes, postgame cache invalidation and disconnection with an independently completing public scan. Rust tests cover actual captured payloads and malformed inputs. The live test is ignored in normal test runs.

Remaining validation: actual lobby/champion-select transitions, client restart/account switching under load, and injected 401/403/429/network failures were not exercised against Riot. Their handling is implemented; do not claim those live scenarios have been verified. Other SGP regions and persistent disk history are intentionally outside this first release. No homeserver files were modified or deployed.

## Champion responsiveness (0.14.4)

Champion ID and visible pick intent update directly from the native roster, independent of server enrichment. Champion-only changes retain local pagination, samples, profiles and ranks. Public champion-specific enrichment is debounced by 600 ms; stream revisions reject obsolete replies. Membership/account changes still cancel and rebuild the full scan. The homeserver contract needs no changes. Faster-than-poll delivery could later use local LCU session events; it does not belong in the public server API.

Loading completion uses the documented local `/liveclientdata/gamestats` `gameTime` field, with a 400 ms request timeout. A positive clock is required, not merely LCU InProgress or champion detection. Source: https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api . Native loading completion and live swap timing need verification in a running client; regression tests cover the desktop lifecycle without assuming a live game.
