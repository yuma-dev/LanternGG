# Personal Match History & Stats — Implementation Spec

This is the authoritative spec for the match-history / personal-stats feature. Two work
streams implement it (Rust backend, Svelte frontend); **section 3 (the contract) is the
interface both sides must match exactly** (serde `rename_all = "camelCase"` on the Rust side).

Goals:

- Persist the player's full match history locally (SQLite), backfilled as deep as the LCU
  allows, and kept fresh automatically.
- Show a new match **instantly** after the game ends (provisional data from the end-of-game
  stats block / fast list polling), finalizing fields as the full match detail becomes
  available.
- First-class **Arena** support: placement, subteams, augments per player, and aggregate
  per-augment personal stats.
- "Recently played with" teammate aggregation with winrates.
- Personal stats surfaced elsewhere in the app (home screen, champion pages).

---

## 1. Data sources (all via the existing `lcu::Lcu` connector)

| Endpoint | Use |
|---|---|
| `GET /lol-summoner/v1/current-summoner` | `puuid`, `gameName`, `tagLine`, `summonerId`, `profileIconId`, `summonerLevel` — the active account |
| `GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=A&endIndex=B` | Paged match list. Response: `{ games: { games: [...] } }`. **Each game here contains ONLY the local player's participant.** Page newest-first in chunks of 100 (`0..99`, `100..199`, …) until an empty page or an error (deep offsets may be rejected by the service — stop gracefully, that's the cap). |
| `GET /lol-match-history/v1/games/{gameId}` | Full match detail: all participants + `participantIdentities` (puuid, gameName, tagLine). This is the canonical record. |
| `GET /lol-end-of-game/v1/eog-stats-block` | End-of-game stats, available the moment the game ends (404 before). Shape differs from match-history; normalize best-effort (see 4.3). |
| gameflow phase (already polled in `orchestrate()`) | Trigger post-game sync on `PreEndOfGame` / `EndOfGame` / leaving `InProgress`. |

Field notes (match detail `participants[].stats`):

- Classic: `win`, `kills`, `deaths`, `assists`, `totalDamageDealtToChampions`,
  `totalDamageTaken`, `totalHeal`, `goldEarned`, `totalMinionsKilled` + `neutralMinionsKilled`,
  `champLevel`, `item0..item6`, `perk0`, `perkSubStyle`.
- Arena (queueId **1700**, also 1710/1704 variants; `gameMode == "CHERRY"`): additionally
  `playerAugment1..playerAugment6` (0 = empty), `playerSubteamId` (1..8), `subteamPlacement`
  (1..8). **Arena "win" = placement 1–4** (compute; the raw `win` flag only means 1st).
- `participants[].championId`, `spell1Id`, `spell2Id`, `teamId`.
- Identity join: `participantIdentities[].participantId` → `player.{puuid, gameName, tagLine}`
  (older fields `summonerName`). Riot ID string = `gameName#tagLine`, fall back to
  `summonerName`, else `""`.

Arena subteam id → name (for display, done frontend-side):
`1: Poros, 2: Minions, 3: Scuttles, 4: Krugs, 5: Raptors, 6: Sentinels, 7: Wolves, 8: Gromps`.

Augment id → name/icon: **frontend** fetches
`https://raw.communitydragon.org/latest/cdragon/arena/en_us.json` once (cache like
`lol.svelte.ts` does for Data Dragon). Entries: `{ id, name, apiName, rarity, desc,
iconLarge, iconSmall }`; icon URL = `https://raw.communitydragon.org/latest/game/` +
`iconLarge` lowercased. Rarity: 0 = silver, 1 = gold, 2 = prismatic. Missing icon → render
a neutral placeholder tile, never a broken image.

---

## 2. Storage (Rust)

SQLite via `rusqlite` (feature `bundled`), file: `<app_data_dir>/matchhistory.sqlite3`.
Open once at startup on a dedicated struct (`store.rs`), guarded by a `Mutex` (all access
from async tasks via `tokio::task::spawn_blocking` or just short lock holds — queries are
milliseconds). `PRAGMA journal_mode=WAL;`.

```sql
CREATE TABLE IF NOT EXISTS accounts (
  puuid TEXT PRIMARY KEY,
  riot_id TEXT NOT NULL DEFAULT '',
  profile_icon_id INTEGER,
  summoner_level INTEGER,
  last_seen_ms INTEGER NOT NULL DEFAULT 0,
  backfill_done INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS matches (
  game_id INTEGER NOT NULL,
  puuid TEXT NOT NULL,              -- owning account (history is per-account)
  queue_id INTEGER NOT NULL DEFAULT 0,
  game_mode TEXT NOT NULL DEFAULT '',
  game_creation_ms INTEGER NOT NULL DEFAULT 0,
  game_duration_sec INTEGER NOT NULL DEFAULT 0,
  game_version TEXT,
  detail TEXT NOT NULL DEFAULT 'list',   -- 'list' | 'eog' | 'full'
  raw TEXT NOT NULL,                      -- raw JSON as fetched (full detail once available)
  PRIMARY KEY (game_id, puuid)
);
CREATE INDEX IF NOT EXISTS idx_matches_acct_time ON matches(puuid, game_creation_ms DESC);
CREATE TABLE IF NOT EXISTS participants (
  game_id INTEGER NOT NULL,
  owner_puuid TEXT NOT NULL,         -- account whose history this row belongs to
  puuid TEXT,                        -- this participant's puuid (NULL if unknown)
  riot_id TEXT NOT NULL DEFAULT '',
  is_self INTEGER NOT NULL DEFAULT 0,
  champion_id INTEGER NOT NULL DEFAULT 0,
  team_id INTEGER NOT NULL DEFAULT 0,
  subteam_id INTEGER,
  placement INTEGER,
  win INTEGER NOT NULL DEFAULT 0,    -- arena: placement <= 4
  kills INTEGER NOT NULL DEFAULT 0, deaths INTEGER NOT NULL DEFAULT 0, assists INTEGER NOT NULL DEFAULT 0,
  damage INTEGER NOT NULL DEFAULT 0, damage_taken INTEGER NOT NULL DEFAULT 0, healed INTEGER NOT NULL DEFAULT 0,
  gold INTEGER NOT NULL DEFAULT 0, cs INTEGER NOT NULL DEFAULT 0, level INTEGER NOT NULL DEFAULT 0,
  items TEXT NOT NULL DEFAULT '[]',      -- JSON int array item0..item6
  augments TEXT NOT NULL DEFAULT '[]',   -- JSON int array (non-zero playerAugment1..6)
  spells TEXT NOT NULL DEFAULT '[]',     -- JSON [spell1Id, spell2Id]
  keystone INTEGER, sub_style INTEGER,
  PRIMARY KEY (game_id, owner_puuid, champion_id, riot_id)  -- see note
);
CREATE INDEX IF NOT EXISTS idx_part_owner ON participants(owner_puuid, game_id);
CREATE INDEX IF NOT EXISTS idx_part_teammate ON participants(owner_puuid, puuid);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
```

Note on the participants PK: participant rows have no stable id across sources; simplest
correct approach is **delete + reinsert all participant rows for a game whenever the match
is (re)written**, inside one transaction. Then the PK above can simply be
`(game_id, owner_puuid, rowid-ish)` — feel free to use an `INTEGER PRIMARY KEY` rowid
instead; uniqueness is guaranteed by the delete-first upsert. Aggregate queries (teammates,
augments, champions, summary) are plain SQL over these tables.

Upsert rule: a `full` record always overwrites `eog`/`list`; `eog` overwrites `list`;
never downgrade detail level. `meta` stores `active_puuid` (last connected account) so the
UI works with the client closed.

---

## 3. THE CONTRACT — Tauri commands & events

TypeScript shapes (frontend puts these in `src/lib/types.ts`; Rust mirrors with serde
camelCase). All commands are registered in `lib.rs`'s `generate_handler!`.

```ts
export interface MhAccount {
  puuid: string;
  riotId: string;              // "Name#TAG" or ""
  profileIconId: number | null;
  summonerLevel: number | null;
}
export interface MhStatus {
  connected: boolean;          // LCU currently reachable
  account: MhAccount | null;   // active account (live or last-known)
  syncing: boolean;            // backfill or post-game finalize in flight
  backfillDone: boolean;
  totalGames: number;          // matches stored for the active account
  fullGames: number;           // matches with detail == 'full'
  lastSyncMs: number | null;
}
export interface MhParticipant {
  puuid: string | null;
  riotId: string;
  championId: number;
  teamId: number;
  subteamId: number | null;    // arena 1..8, else null
  placement: number | null;    // arena 1..8, else null
  win: boolean;
  kills: number; deaths: number; assists: number;
  damage: number; damageTaken: number; healed: number;
  gold: number; cs: number; level: number;
  items: number[];             // 7 slots, 0 = empty, index 6 = trinket
  augments: number[];          // arena augment ids (non-zero only)
  spells: number[];            // [spell1Id, spell2Id]
  keystone: number | null;
  subStyle: number | null;
  isSelf: boolean;
}
export interface MhMatch {
  gameId: number;
  queueId: number;
  mode: string;                // gameMode: "CLASSIC" | "ARAM" | "CHERRY" | ...
  gameCreationMs: number;
  gameDurationSec: number;
  gameVersion: string | null;
  detail: "list" | "eog" | "full";
  me: MhParticipant;
  participants: MhParticipant[];   // all (includes me); just [me] while detail == 'list'
}
export interface MhPage { total: number; matches: MhMatch[] }
export interface MhTeammate {
  puuid: string;
  riotId: string;
  games: number;
  wins: number;
  lastPlayedMs: number;
  championIds: number[];       // their most recent champions, newest first, up to 3
}
export interface MhAugmentStat {
  augmentId: number;
  games: number;
  wins: number;                // placement <= 4
  top1: number;
  placementSum: number;        // avg = placementSum / games
}
export interface MhChampStat {
  championId: number;
  games: number; wins: number;
  kills: number; deaths: number; assists: number;   // sums
  placementSum: number;        // arena games only contribute; 0 otherwise
  arenaGames: number;
}
export interface MhSummary {
  games: number; wins: number;
  last20: { games: number; wins: number };
  kills: number; deaths: number; assists: number;   // sums over all games
  arena: { games: number; top1: number; top4: number; placementSum: number };
  topChampions: MhChampStat[];  // top 5 by games
}
```

Commands (names exact):

| Command | Args | Returns |
|---|---|---|
| `mh_status` | — | `MhStatus` |
| `mh_matches` | `{ offset: number, limit: number, queueId?: number \| null }` | `MhPage` (newest first; `queueId` null/absent = all; **special value `-1700` = all arena variants** — implement as `queue_id IN (1700, 1704, 1710)`) |
| `mh_teammates` | `{ limit: number }` | `MhTeammate[]` — other players who shared the **self player's team/subteam** in `full` matches, aggregated, ordered by games desc then lastPlayed desc; exclude self; only players with ≥ 2 shared games |
| `mh_augment_stats` | — | `MhAugmentStat[]` (self's arena games) |
| `mh_champion_stats` | `{ queueId?: number \| null }` | `MhChampStat[]` (self, all queues or filtered; same `-1700` convention) |
| `mh_summary` | — | `MhSummary` |
| `mh_force_sync` | — | `null` (kicks a sync pass; no-op if disconnected) |

Teammate semantics: same `team_id` for classic/ARAM; same `subteam_id` for arena (mode CHERRY).

Events (backend → frontend):

| Event | Payload |
|---|---|
| `match-history-updated` | `{ reason: "backfill" \| "new-match" \| "finalized" \| "sync", totalGames: number }` — emitted after any DB change (throttle backfill emits to ~1/2s). Frontend re-queries what it shows. |

---

## 4. Backend behavior (`match_sync.rs` + `store.rs`)

### 4.1 Sync loop
A dedicated `tauri::async_runtime::spawn` task (mirrors `orchestrate()`'s
connect/rediscover pattern — own `lcu::discover()`/connection cache, poll ~2s):

1. On (re)connect: fetch current summoner → upsert `accounts`, set `meta.active_puuid`.
2. **Incremental head sync**: fetch page `0..24`; insert unknown games (`detail='list'`),
   then fetch full detail for any game that isn't `full` yet (newest first).
3. **Backfill** (once per account until exhausted): page `100`-sized chunks from where the
   incremental pass left off, inserting `list` rows, then fetch full details for all
   non-full games, newest first, sequentially with a ~150 ms delay between requests (LCU is
   local but be polite). Set `backfill_done` when a page comes back empty/errored.
   Backfill must be resumable across app restarts (derive position from what's stored, or
   just re-page — inserts are idempotent).
4. **Post-game fast path**: when gameflow phase leaves `InProgress` (or is
   `PreEndOfGame`/`EndOfGame`/`WaitingForStats`):
   - Immediately try `eog-stats-block`; if parseable, upsert as `detail='eog'` and emit
     `new-match`.
   - Poll the list endpoint (`0..9`) every 5 s (up to 10 min) until a new gameId shows,
     fetch its full detail, upsert `full`, emit `finalized`.
5. `mh_force_sync` triggers step 2 out of band (use a `tokio::sync::Notify`).

`syncing` in `MhStatus` = any of steps 2–4 currently running.

### 4.2 Normalization (match-history shapes)
One function normalizes a full match-detail JSON (and the self-only list shape) into the
`matches` + `participants` rows. Defensive: every field via `.get()...unwrap_or_default()`.
Arena: `win = subteamPlacement in 1..=4`; collect non-zero `playerAugment1..6`.
CS = `totalMinionsKilled + neutralMinionsKilled`.

### 4.3 EOG normalization
`eog-stats-block` shape differs (teams → players with a `stats` map; arena has 8 teams of
2 with `playerAugment*` fields on players or stats). Normalize best-effort: extract what
cleanly maps (champion, kda, damage, items, augments, placement); leave the rest zero/null.
It's provisional — the `full` upsert replaces it. If parsing fails entirely, skip silently
(the fast-path list poll still delivers the match within seconds).

### 4.4 Commands
Straight SQL over the store; compute nothing the frontend can compute (rates, averages).
All commands must work with the LCU disconnected (serve from DB using `meta.active_puuid`).
`mh_status.connected` reflects the sync loop's current connection state (share an
`AtomicBool`/mutex cell).

---

## 5. Frontend

### 5.1 Structure

- `src/lib/mh.svelte.ts` — reactive store (`class MhState`), mirrors `state.svelte.ts`
  style: holds `status`, first page(s) of `matches` (infinite scroll via `mh_matches`
  paging), `teammates`, `summary`, `augmentStats`, `championStats`, current queue filter;
  subscribes to `match-history-updated` and refreshes whatever is loaded (debounced ~300ms).
  Also owns the **augment catalog** (communitydragon fetch, id → {name, icon, rarity}) and
  a `championById` map derived from `app.champions`.
- `src/lib/tauri.ts` — typed wrappers for the 7 commands + event (follow existing style).
- `src/lib/ui.ts` — add helpers: `timeAgo(ms)`, `fmtNum(n)` (locale separators),
  `queueName(queueId)` (420 Ranked Solo, 440 Ranked Flex, 400 Normal, 430 Blind, 480/490
  Quickplay, 450 ARAM, 1700/1704/1710 Arena, 900/1900 URF, else "Custom/Other"),
  `placementLabel(n)` ("1st"…"8th"), plus arena subteam name/color maps.
- Navigation: add `page = $state<"main" | "profile">("main")` to `AppState`. TitleBar gets
  a **"My Stats"** tab after the mode tabs (separated by a subtle divider), active when
  `app.page === "profile"`; mode tabs and champion select switch back to `"main"`. Logo →
  `home()` also resets to `"main"`. `+page.svelte` renders `<ProfileView/>` when
  `page === "profile"`.

### 5.2 Components (new, under `src/lib/components/profile/`)

- `ProfileView.svelte` — page layout (see design, §6).
- `MatchCard.svelte` — one match row, expandable.
- `MatchScoreboard.svelte` — expanded detail (arena: subteams by placement; classic: two teams).
- `RecentlyPlayedWith.svelte` — sidebar card.
- `TopChampions.svelte` — sidebar card (top champs, WR, KDA).
- `AugmentStats.svelte` — the augments tab (arena augment table).
- `SummaryHeader.svelte` — profile header with account + headline stats.

### 5.3 Stats flowing into the rest of the app (required)

- **HomeScreen**: below the existing content, a "Recent matches" strip — the last 5 matches
  as compact cards (placement/result color, champion icon, KDA, time ago) + a winrate chip
  for the last 20; clicking anything opens the profile page. Render nothing (no empty box)
  when there's no data yet.
- **ChampionHeader** (build pages): when personal data exists for the viewed champion
  (match the current mode: arena filter for arena mode, else all queues), show a small
  "You: 12 games · 58% WR" chip. Hidden when no games.
- **ArenaView / ChampionAugments**: for each augment row where personal stats exist, a
  muted suffix chip "you: 8g · avg 3.1". Hidden when no games with that augment.

### 5.4 Instant display & progressive fill

`detail === "eog"` or `"list"` matches render normally but the scoreboard area shows a
shimmer/placeholder ("Finalizing…") and missing numeric fields render as "–". The
`finalized` event refresh replaces them in place (keyed `{#each}` by `gameId` so expansion
state survives).

---

## 6. Visual design (follow exactly; all colors from `app.css` tokens unless given)

General: everything uses the existing card language — `background: var(--card)`,
`border: 1px solid var(--line)`, `border-radius: 10px`. Section titles: 11px, 600,
uppercase, letter-spacing 0.08em, color `var(--faint)`. Numbers use `.tabnum`.

**New tokens** (add to `app.css` `:root`):

```css
--p1: #e6b450;      /* 1st — gold */
--pwin: #1fd187;    /* 2nd–4th — green */
--ploss: #f0616b;   /* 5th–8th / defeat — red */
/* arena subteam accents */
--st-poro: #ff8fab; --st-minion: #4cc2ff; --st-scuttle: #3ddc97; --st-krug: #ffa94d;
--st-raptor: #ff6b6b; --st-sentinel: #b197fc; --st-wolf: #94a3b8; --st-gromp: #a3d977;
```

Result color rule (used everywhere): arena placement 1 → `--p1`, 2–4 → `--pwin`,
5–8 → `--ploss`; classic win → `--pwin`, loss → `--ploss`.

### ProfileView layout
Max-width matches `.inner` (fills it). Grid: main column `1fr` + sidebar `300px`,
gap 18px; sidebar stacks below on narrow widths (< 900px).

Top: **SummaryHeader** card spanning both columns — left: profile icon (Data Dragon
`cdn/<v>/img/profileicon/<id>.png`, 56px, rounded 12px, 1px `--line-3` border) with the
summoner level as a small pill overlapping the bottom edge, Riot ID (17px 700, tag in
`var(--muted)`); right: 4 stat blocks (label over value, value 20px 700 tabnum):
"Last 20" winrate (value colored by ≥50% green / <50% red), overall winrate + games,
KDA (`(k+a)/max(1,d)` formatted 2dp), Arena avg place (or "–" if none). Far right: a
"Sync" ghost button (`mh_force_sync`) with a spinning indicator while `status.syncing`,
and a subtle "n games synced" caption.

Below header, main column:
- **Filter row**: chip buttons `All · Arena · Ranked · ARAM · Other` (queue filter;
  Arena = `-1700`, Ranked = 420 — plus a second chip for Flex only if you want; keep the
  5 listed). Chips styled like existing `StyleChips` (reuse the pattern: pill, active =
  `--text` on `--card-2` with `--line-3` border; inactive = `--muted`).
- **Match list**: `MatchCard` rows, 8px gap. Infinite scroll: an IntersectionObserver
  sentinel loads the next 25.

### MatchCard (collapsed, ~72px, cursor pointer)
Horizontal flex, 14px padding, with a **4px left accent bar** (result color, full height,
rounded) — like Blitz. Columns:

1. Result block (min-width 92px): placement label ("1ST" 15px 800, result color; classic:
   "Victory"/"Defeat") over `queueName` + `timeAgo` (10.5px, `--faint`).
2. Champion: 42px round-rect icon (8px radius) with level badge (10px, bottom-right,
   `--inset` bg). Spells + keystone stacked next to it at 18px each (keystone icon via
   `lol.perkIcon`).
3. KDA block: "6 / 6 / 3" (13.5px 700; deaths in `--ploss`) over "1.50 KDA" (11px,
   `--text-3`).
4. Damage block: DPM value (13.5px 700, tabnum) over "1,715 DPM" style caption — top line
   is damage total formatted, caption "DMG · <dpm> DPM" (11px `--text-3`).
5. Items: 7 tiles 26px (6px radius, `--inset` bg, 1px `--line` border; empty slot = bare
   tile). Trinket separated by 4px extra gap.
6. Arena only — Augments: up to 6 tiles 24px, round, border tinted by rarity (silver
   `--line-3`, gold `--gold`, prismatic `--prismatic`).
7. Right edge: chevron (rotates when expanded), `--dim`.

`detail !== "full"`: a tiny pulsing dot + "finalizing" caption under the time-ago.
Hover: `border-color: var(--line-3)`; background unchanged. Expansion animates height
(simple `{#if}` + CSS is fine).

### MatchScoreboard (expanded)
Inside the card, separated by `border-top: 1px solid var(--line)`, `--card-2` background.

Arena (CHERRY): subteams sorted by placement. Each subteam: a header row —
`2ND · KRUGS` (11px 800, subteam accent color) + summed K/D/A (`--text-3`) — then its 2
player rows. Player row (36px): champ icon 26px, riot name (12.5px; **self row**: name in
`--text` 700 + 3px left accent in result color; others `--text-2`), augments (5×20px
rarity-tinted tiles), items (7×20px), KDA (11.5px tabnum), damage: right-aligned number +
a 64px horizontal bar under it (2.5px tall, rounded; width ∝ damage / max damage in
match, colored by the subteam accent).
Classic/ARAM: two groups — "VICTORY" (`--pwin`) / "DEFEAT" (`--ploss`) headers with team
K/D/A; same row layout minus augments/placement, damage bar colored by result.
Unknown players (`detail != full`): 3 shimmer rows.

### RecentlyPlayedWith (sidebar card)
Title "RECENTLY PLAYED WITH". Rows (44px): stacked recent-champion icons (up to 2,
20px, overlapping −6px), riot name (12.5px, tag part in `--faint`), right side: `games`
("12g", 11px `--text-3`) + winrate: a 44px bar (3px) + percentage (11.5px 700, colored
green ≥50 / red <50). Empty state: "Play some games with friends to see them here." in
`--faint` 12px. Max 12 rows.

### TopChampions (sidebar card)
Title "TOP CHAMPIONS". Rows: champ icon 28px, name, games ("23g"), WR% colored, KDA
("2.8 KDA", `--text-3`). Max 8. Respects the active queue filter.

### AugmentStats
Reached by a small tab switcher at the top of the main column: `Matches · Augments`
(same chip style as filters; Augments tab hides the filter row — it's always arena).
Table: sticky header row (11px uppercase `--faint`): AUGMENT · GAMES · TOP 4 · TOP 1 ·
AVG PLACE. Rows 44px: augment icon 26px (rarity-tinted border) + name (12.5px, rarity
color for prismatic/gold, `--text-2` silver), games tabnum, Top4% as number + 56px bar
(green), Top1% number (gold when > 25%), avg placement (colored: ≤ 3.5 green, ≥ 5.5 red,
else default). Sortable by clicking headers (default: games desc). Min games filter chip
"3+ games" toggle. Empty state when no arena games.

### HomeScreen strip
Section title "RECENT MATCHES" + "View all →" ghost link (opens profile). 5 compact
cards in a row (flex, wrap): 150px wide, 10px padding: result label + time ago, champion
icon 30px + KDA. Left 3px accent = result color. Plus one leading summary chip card:
"LAST 20" + big winrate% colored. Clicking any card → profile page.

Polish rules: no layout shift while loading (skeleton shimmer blocks sized like the final
content, using a subtle `--card-2`→`--line` gradient animation); `fadein` animation on
first render of the list; all icons `border-radius` consistent; nothing ever shows a raw
`NaN`/`undefined`/broken img.

---

## 7. Quality bars

- `cargo check` clean (warnings OK, no errors); `npm run check` (svelte-check) clean;
  `npm run build` (vite) succeeds.
- No Claude/AI attribution anywhere (code, comments, commits).
- Comments follow the existing codebase voice: explain constraints/whys, not whats.
- Everything defensive: LCU shapes vary by patch — a missing field must never panic or
  render as garbage.
