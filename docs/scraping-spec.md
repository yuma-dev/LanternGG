# LanternGG - metasrc Scraping Spec (handoff)

How the app reliably scrapes every mode + filter dimension from metasrc, what data it
produces, and where the code lives. Pair this with [metasrc-scraping-findings] in memory
and [ui-data-contract.md](ui-data-contract.md) (the data shape for the UI).

## Architecture (where things live - all in `src-tauri/src/lib.rs` unless noted)

- **Hidden harvester WebView** - a Tauri WebView2 window (warmed on a metasrc build page so
  Cloudflare clears once per session). `navigate_harvester(url)` drives it.
- **`HARVEST_INIT_SCRIPT`** - injected at document-start (immune to page CSP). Runs only in
  the top metasrc frame. It detects the page type and extracts:
  - build pages → a `Build` object (`extract()`), POST `/build`
  - the augment tier-list page → all augments (`extractAugments()` + tooltip fetch), POST `/augments`
- **Localhost listener** (`start_harvest_server`, 127.0.0.1:38765) - receives the POSTs.
  Build → `BUILD_TX` channel → orchestrator. Augments → `data/augments.json`.
- **Ad-blocking** - `adblock.rs` (WebView2 `WebResourceRequested`, allowlist metasrc+cloudflare).
- **Orchestrator** (`orchestrate`) - watches the LCU; on champ-select LOCK, calls
  `scrape()` then `push_build()`.
- **URL builder** - `metasrc_url(slug, mode, &BuildQuery)`.
- **Riot static data** - `riotdata.rs` (championId↔slug, spell→id, mode→map).

## URL structure (how every filter dimension is encoded)

`metasrc_url(slug, mode, &BuildQuery { lane, style, rank, region, patch })`:

| Dimension | Encoding | Values | Status |
|---|---|---|---|
| **mode** | path | `/lol/build/{c}` (SR) · `/lol/{aram\|arena\|urf\|mayhem}/build/{c}` | ✅ confirmed |
| **lane** (SR only) | path segment | `/lol/build/{c}/{top\|jungle\|mid\|adc\|support}` (`bottom`→`adc`); a champ's PRIMARY lane redirects to the bare URL | ✅ confirmed |
| **build style** | query | `?build={recommended\|ap\|onhit\|crit\|cdr\|mpen\|...}` (recommended = omit) | ✅ confirmed |
| **rank** | query | `?ranks={gold+\|platinum+\|emerald+\|diamond+\|master+\|grandmaster+\|challenger}` (literal `+`, not encoded) | ✅ confirmed |
| **region** | query | `?region={na\|euw\|kr\|...}` (param name inferred from the AJAX dropdown) | ⚠️ inferred - confirm live |
| **patch** | query | `?patch={26.13\|26.12\|...}` (param name inferred) | ⚠️ inferred - confirm live |

Params combine with `&`. Defaults (`all`/`recommended`/empty) are omitted. Champion slug rules:
hyphenated display name, apostrophes/dots stripped (`master-yi`, `miss-fortune`); Wukong → `monkeyking`
(see `riotdata::metasrc_slug`).

Extra metasrc sub-pages (not currently scraped separately, data is inline on the build page):
`/lol/build/{c}/{lane}/counters`, `/synergies`, `/runes`, `/stats`.

## The `Build` object (what `extract()` returns)

Common to all modes: `champion, mode, lane, rank, region, style, availableStyles[], patch,
tier, winRate, runes{primaryStyleId, subStyleId, selectedPerkIds[9]} | null,
summonerSpells[≤2], skillPriority, itemBlocks[{title, items[id]}],
recommendedBans[slug], teamSynergies[{slug, winRate}],
matchups{strongAgainst[], evenAgainst[], weakAgainst[]} (each [{slug, winRate}])`.

Arena/Mayhem additionally: `championAugments[{id, slug, tier, rarity}]` (champion-SPECIFIC
tiers), and `itemBlocks` includes `Prismatic Items` + `Round 4/6/9 Options`.

itemBlock titles (normalized, champion-agnostic): `Starting Items, Core Items, Item Build
Order, Slot Options, Boots, Elixirs, Trinkets` (SR/ARAM/URF) + `Prismatic Items, Round N
Options` (Arena).

## Augments (two sources, joined by augment `id`)

1. **Global** - `data/augments.json` (237 augments): `{id, name, slug, rarity, tier,
   pickRate, games, icon, desc}`. Scraped from `/lol/arena/tier-list/augments` (table
   columns 1=name,2=rarity,3=tier,4=pickRate,5=picks) + the `/lol/tooltip/augments/arena`
   endpoint for descriptions. Re-runnable by pointing the harvester at the tier-list page.
2. **Per-champion** - `Build.championAugments` (Aurora: 193 augments) gives the
   champion-SPECIFIC `tier` per augment id. Join with the global file for name/pick/games/icon/desc.

Augment icon: `https://cdn.metasrc.com/static/augments/{slug}/{slug}_large.png`. ~20 globals
have a null icon (slug edge case). Riot policy: don't surface augment WIN rates publicly - pick
rate / games / tier are what we store.

## Per-mode coverage (vs. the requested scope)

| Mode | What we scrape | Status |
|---|---|---|
| **Draft/Ranked (SR)** | build styles, lane, rank (region/patch via URL), runes, items, spells, skills, stats, recommended bans, team synergies, matchups | ✅ (region/patch param names to confirm) |
| **ARAM** | same as SR minus lanes | ✅ |
| **URF** | same as SR minus lanes | ✅ |
| **Mayhem** | same as ARAM **+ championAugments** (ARAM variant - also has runes) | ✅ |
| **Arena** | rank, runes(if any), items incl. **Prismatic Items** + Round options, **championAugments**, synergies; global augment table → `augments.json` | ✅ |

Known gaps / refinements:
- region/patch param names are inferred - confirm by loading e.g. `?region=kr` live and diffing.
- Arena "duo build" (best-partner synergy build) is partially covered by `teamSynergies`; a
  dedicated duo-pick path isn't extracted yet.
- A specific "recommended augment pick order" (vs. the full tier list) isn't separated out.
- The scraper is currently invoked by the orchestrator (champ-select) + the harvester warm-up
  URL. The UI will call it via a Tauri command - wire `scrape(rx, slug, mode, &BuildQuery)`
  behind a command (serialize on the shared harvester) when building the UI.

## How to extend
- **New data section**: add a branch in the `extract()` node loop (anchor on the metasrc CDN
  asset path or a section heading), add the field to the return object. Re-verify by writing
  the harvested `/build` JSON to a temp file (see git history for the `dbg-build-*` pattern).
- **New filter**: add a field to `BuildQuery` + a line in `metasrc_url`.
- **Refresh augments**: point the harvester warm-up (or a future command) at
  `/lol/arena/tier-list/augments`; it rewrites `data/augments.json`.

## Performance & benchmarking
- **Automated benchmark**: run the app with `LANTERN_BENCH=1` (optionally `LANTERN_BENCH_CHAMP=<slug>`)
  to sweep one champion across all five modes after warm-up and log per-mode scrape latency
  (`[bench] …`). Also exposed as the `benchmark_modes_cmd(champion)` Tauri command for the UI.
- **Measured (Aurora, warm harvester)** after the fix below: sr 371ms · aram 534ms · arena 608ms
  · urf 326ms · mayhem 444ms. All modes ~0.3-0.6s.
- **Fix that mattered**: Arena and Mayhem have **no rune page** on metasrc, so the old harvester
  waited out the full ~5s rune force-timeout for them (5286ms / 5285ms before). `go()` now
  exempts rune-less modes (`noRuneMode()`), and the poll cadence is 250ms (force at n>20). This
  cut Arena/Mayhem ~9-12×. If a future mode also lacks runes, add it to `noRuneMode()`.

## Gotchas (also in memory)
- Rune refs: **do not dedup** - scan raw refs from the end for the 11-block (repeated adjacent
  shards like `5008,5008` are legitimate). [metasrc-scraping-findings]
- `additional_browser_args` breaks WebView2 navigation in this wry version - don't use it.
- `fetch(..., {keepalive:true})` caps bodies at 64KB - omit for large POSTs.
- The init script is a Rust `r##"..."##` raw string (the JS contains `"#`).
- Push side: one dedicated rune page, replaced each time (never accumulate → avoids
  "Max pages reached" / 413). Auto-push fires on LOCK, never hover.
- Item sets go to DISK (`Config/Global/Recommended/LanternGG-<style>.json`), not the LCU account
  store - only the disk files honour `priority`, which is what auto-selects ours in the shop. One
  file per style with data, since the client reads item sets at game START: a style not on disk by
  then can never be reached, and writing them all is what lets you change build mid-game from the
  shop dropdown. Only the applied style gets `priority` + the top `sortrank`. Our own stale files
  are swept each push (matched by the two-separator title), other apps' are left alone.
