# LanternGG — UI Data & Asset Contract (for the design agent)

You are designing the UI for **LanternGG**, a native desktop League of Legends companion app
(Windows, Tauri + Svelte). This document tells you **only what data the UI has to work with
and what image assets are available**. It deliberately contains **no design direction** — the
visual design is yours to propose. Everything below is real, accurate data the app actually
produces. Real, working image URLs are included so you can mock with real icons.

---

## 1. What the app does (context, 1 paragraph)

LanternGG scrapes League build data (runes, items, summoner spells, skill order, and — for
Arena/Mayhem — augments) for any champion, game mode, role, and "build style". It also talks
to the running League client: it shows live client state and, the moment the player locks a
champion in champ select, it auto-applies the matching runes/items/spells. So the UI has two
broad jobs: **(A) browse/preview builds**, and **(B) show live client + auto-apply status.**

---

## 2. Navigation dimensions (the selectors a build depends on)

A build is uniquely identified by **champion × mode × role × style**. The UI needs controls for:

- **Champion** — ~170 champions, searchable/filterable. Each has a slug (`aurora`,
  `master-yi`), a display name (`Aurora`, `Master Yi`), and a numeric id (`893`).
- **Game mode** — one of:
  - `sr` — Summoner's Rift (Ranked / Draft). **Has roles.**
  - `aram` — ARAM. No roles.
  - `arena` — Arena (2v2v2v2). No roles. **Has augments + prismatic items.**
  - `urf` — URF. No roles.
  - `mayhem` — Mayhem (ARAM variant). No roles. **Has augments.**
- **Role / lane** — *only for `sr`*: `top`, `jungle`, `middle`, `bottom`, `support`. A champion
  has one or more playable roles; each role is a different build with its own stats.
- **Build style** — a per-champion dropdown. Each style is a *completely different build*.
  `recommended` is always the default. Other styles vary by champion, e.g. Aurora offers:
  `Recommended, AP, On-Hit, Crit, CDR, MPen, Mana, HP, MR, MS, AD, AR, SV, LS`. Provided as a
  list of `{ param, label }`.
- **Patch** — e.g. `26.12` (display) / data dragon `16.13.1` (assets). Shown as a label.

---

## 3. The Build object (the core of screen A)

```ts
interface Build {
  champion: { slug: string; name: string; id: number; icon: string };
  mode: 'sr' | 'aram' | 'arena' | 'urf' | 'mayhem';
  role?: 'top' | 'jungle' | 'middle' | 'bottom' | 'support'; // sr only
  style: string;                       // 'recommended', 'onhit', ...
  availableStyles: { param: string; label: string }[];
  patch: string;                       // '26.12'

  stats: {
    tier: string;        // 'S+' | 'S' | 'A' | 'B' | 'C' | 'D'
    winRate: number;     // 48.85
    pickRate: number;    // 2.34
    banRate: number;     // 1.65
    roleRate?: number;   // 81.07  (how often played this role)
    games: number;       // 356353
  };

  runes: {               // null for modes/champs without a rune page (rare)
    primaryStyle: Rune;  // tree, e.g. Domination
    subStyle: Rune;      // tree, e.g. Sorcery
    keystone: Rune;
    primary: Rune[];     // 3 minor runes in the primary tree
    secondary: Rune[];   // 2 minor runes in the secondary tree
    shards: Rune[];      // 3 stat shards (offense, flex, defense rows)
  };

  summonerSpells: Spell[]; // exactly 2

  skillOrder: {
    priority: string;        // 'Q > E > W'   (max order)
    perLevel: string[];      // length 18, each 'Q'|'W'|'E'|'R' — what to level at each level
  };

  // Item recommendations, grouped into labeled blocks (these exact titles, in this order):
  itemBlocks: {
    title: 'Starting Items' | 'Core Items' | 'Item Build Order' | 'Slot Options'
         | 'Boots' | 'Elixirs' | 'Trinkets';
    items: Item[];
  }[];

  // ----- Arena / Mayhem ONLY -----
  augments?: {
    rarity: 'silver' | 'gold' | 'prismatic';
    list: Augment[];     // ordered best→worst (tier list)
  }[];
  prismaticItems?: Item[]; // arena only

  // ----- Optional extras metasrc provides (use if useful, ignore if not) -----
  matchups?: {
    strongAgainst: Matchup[];
    evenAgainst: Matchup[];
    weakAgainst: Matchup[];
  };
  recommendedBans?: { champion: ChampRef; }[];
  teamSynergies?: { champion: ChampRef; winRate: number }[];
}

interface Rune    { id: number; name: string; icon: string; }
interface Spell   { id: number; name: string; icon: string; }   // id is the Riot key, e.g. 4 = Flash
interface Item    { id: number; name: string; icon: string; }
interface Augment { id: number; name: string; rarity: string; icon: string; tier?: string; winRate?: number; }
interface ChampRef{ slug: string; name: string; icon: string; }
interface Matchup { champion: ChampRef; winRate: number; games: number; }
```

Notes:
- **Skill order** is shown two ways by most sites: a compact priority string (`Q > E > W`) and a
  per-level grid (levels 1–18, marking which ability is leveled each level).
- **Item blocks** map 1:1 to how the app pushes them into the client's in-game shop, so keep the
  grouping. "Item Build Order" is the full purchase sequence (includes components); "Core Items"
  is the key completed items; "Slot Options" are situational alternatives.
- **Runes**: the order matters and is fixed — keystone, then 3 primary, then 2 secondary, then 3
  shards. Both `primaryStyle` and `subStyle` are tree icons (Domination, Sorcery, etc.).

---

## 4. Live client / auto-apply state (screen B)

```ts
interface ClientState {
  connected: boolean;                  // is the League client running + reachable
  phase: 'None'|'Lobby'|'Matchmaking'|'ReadyCheck'|'ChampSelect'|'InProgress'|'EndOfGame';
  queueMode?: string;                  // 'CLASSIC' | 'ARAM' | 'CHERRY'(Arena) | 'URF' ...
  lockedChampion?: ChampRef;           // the champ detected/locked in champ select
  autoApply: {
    status: 'idle' | 'scraping' | 'applied' | 'error';
    lastChampion?: ChampRef;
    applied?: { runes: boolean; items: boolean; spells: boolean };
    message?: string;                  // e.g. 'Aurora · SR · Recommended applied'
  };
}
```

The UI should make it obvious, at a glance: is the client connected, what phase, and (when a
build was auto-applied) what got applied to whom. Auto-apply is fully automatic; there is also a
manual "Apply" action for browsing-and-pushing on demand.

---

## 5. Asset URL patterns (all public, all usable directly in mockups)

`{v}` = data dragon version, currently **`16.13.1`**.

| Asset | URL pattern | Example |
|---|---|---|
| Champion square icon | `https://ddragon.leagueoflegends.com/cdn/{v}/img/champion/{ChampId}.png` | `.../Aurora.png` |
| Champion loading art | `https://ddragon.leagueoflegends.com/cdn/img/champion/loading/{ChampId}_0.jpg` | |
| Champion splash art | `https://ddragon.leagueoflegends.com/cdn/img/champion/splash/{ChampId}_0.jpg` | |
| Item icon | `https://ddragon.leagueoflegends.com/cdn/{v}/img/item/{itemId}.png` | `.../3157.png` |
| Summoner spell icon | `https://ddragon.leagueoflegends.com/cdn/{v}/img/spell/{SpellId}.png` | `.../SummonerFlash.png` |
| Rune / keystone / tree icon | `https://cdn.metasrc.com/static/runes/{slug}-{id}.png` (trees: `.../runes/keystones/{slug}-{styleId}.png`) | `.../electrocute-8112.png` |
| Stat shard icon | same metasrc runes pattern | `.../adaptive-force-5008.png` |
| Champion ability icons | `https://cdn.metasrc.com/static/champions/{slug}/skills/icons/{slug}_{Q|W|E|R|passive}.png` | `.../aurora/skills/icons/aurora_Q.png` |
| Mode icon | `https://cdn.metasrc.com/web/assets/lol/modes/{5v5|arena|aram|rotating}.png` | (`rotating` = mayhem) |
| Arena augment data + icons | `https://raw.communitydragon.org/latest/cdragon/arena/en_us.json` (each entry has `name`, `rarity`, `iconLarge`/`iconSmall` paths) | see §7 |

(ChampId is the PascalCase internal id like `Aurora`, `MasterYi`, `MonkeyKing`. SpellId is like
`SummonerFlash`, `SummonerTeleport`, `SummonerDot`=Ignite, `SummonerSmite`. Item/rune/shard ids
are numeric.)

---

## 6. Complete real sample build — Aurora, Summoner's Rift, Mid, Recommended

Every `icon` below is a real, working URL. Use these to mock the build screen with real images.

```json
{
  "champion": { "slug": "aurora", "name": "Aurora", "id": 893,
    "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/champion/Aurora.png" },
  "mode": "sr", "role": "middle", "style": "recommended", "patch": "26.12",
  "availableStyles": [
    {"param":"recommended","label":"Recommended"}, {"param":"ap","label":"AP"},
    {"param":"onhit","label":"On-Hit"}, {"param":"crit","label":"Crit"},
    {"param":"cdr","label":"CDR"}, {"param":"mpen","label":"MPen"}, {"param":"mana","label":"Mana"},
    {"param":"hp","label":"HP"}, {"param":"mr","label":"MR"}, {"param":"ms","label":"MS"},
    {"param":"ad","label":"AD"}, {"param":"ar","label":"AR"}, {"param":"sv","label":"SV"},
    {"param":"ls","label":"LS"}
  ],
  "stats": { "tier": "B", "winRate": 48.85, "pickRate": 2.34, "banRate": 1.65, "roleRate": 81.07, "games": 356353 },

  "runes": {
    "primaryStyle": { "id": 8100, "name": "Domination", "icon": "https://cdn.metasrc.com/static/runes/keystones/domination-8100.png" },
    "subStyle":     { "id": 8200, "name": "Sorcery",    "icon": "https://cdn.metasrc.com/static/runes/keystones/sorcery-8200.png" },
    "keystone":     { "id": 8112, "name": "Electrocute", "icon": "https://cdn.metasrc.com/static/runes/electrocute-8112.png" },
    "primary": [
      { "id": 8139, "name": "Taste of Blood",   "icon": "https://cdn.metasrc.com/static/runes/taste-of-blood-8139.png" },
      { "id": 8140, "name": "Grisly Mementos",  "icon": "https://cdn.metasrc.com/static/runes/grisly-mementos-8140.png" },
      { "id": 8106, "name": "Ultimate Hunter",  "icon": "https://cdn.metasrc.com/static/runes/ultimate-hunter-8106.png" }
    ],
    "secondary": [
      { "id": 8226, "name": "Manaflow Band",   "icon": "https://cdn.metasrc.com/static/runes/manaflow-band-8226.png" },
      { "id": 8210, "name": "Transcendence",   "icon": "https://cdn.metasrc.com/static/runes/transcendence-8210.png" }
    ],
    "shards": [
      { "id": 5005, "name": "Attack Speed",    "icon": "https://cdn.metasrc.com/static/runes/attack-speed-5005.png" },
      { "id": 5008, "name": "Adaptive Force",  "icon": "https://cdn.metasrc.com/static/runes/adaptive-force-5008.png" },
      { "id": 5001, "name": "Health Scaling",  "icon": "https://cdn.metasrc.com/static/runes/health-scaling-5001.png" }
    ]
  },

  "summonerSpells": [
    { "id": 4,  "name": "Flash",    "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/spell/SummonerFlash.png" },
    { "id": 12, "name": "Teleport", "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/spell/SummonerTeleport.png" }
  ],

  "skillOrder": {
    "priority": "Q > E > W",
    "perLevel": ["Q","E","W","Q","Q","R","Q","E","Q","E","R","E","E","W","W","R","W","W"]
  },

  "itemBlocks": [
    { "title": "Starting Items", "items": [
      { "id": 1056, "name": "Doran's Ring",   "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/1056.png" },
      { "id": 2003, "name": "Health Potion",  "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/2003.png" },
      { "id": 1052, "name": "Amplifying Tome","icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/1052.png" },
      { "id": 3340, "name": "Stealth Ward",   "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3340.png" }
    ]},
    { "title": "Core Items", "items": [
      { "id": 6655, "name": "Luden's Companion","icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/6655.png" },
      { "id": 4645, "name": "Shadowflame",      "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/4645.png" },
      { "id": 3089, "name": "Rabadon's Deathcap","icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3089.png" },
      { "id": 3135, "name": "Void Staff",       "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3135.png" },
      { "id": 3157, "name": "Zhonya's Hourglass","icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3157.png" }
    ]},
    { "title": "Item Build Order", "items": [
      { "id": 1056, "name": "Doran's Ring",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/1056.png" },
      { "id": 3145, "name": "Hextech Alternator",  "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3145.png" },
      { "id": 3802, "name": "Lost Chapter",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3802.png" },
      { "id": 6655, "name": "Luden's Companion",   "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/6655.png" },
      { "id": 4645, "name": "Shadowflame",         "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/4645.png" },
      { "id": 3089, "name": "Rabadon's Deathcap",  "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3089.png" },
      { "id": 3157, "name": "Zhonya's Hourglass",  "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3157.png" },
      { "id": 3135, "name": "Void Staff",          "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3135.png" }
    ]},
    { "title": "Slot Options", "items": [
      { "id": 3041, "name": "Mejai's Soulstealer", "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3041.png" },
      { "id": 3102, "name": "Banshee's Veil",      "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3102.png" },
      { "id": 3165, "name": "Morellonomicon",      "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3165.png" }
    ]},
    { "title": "Boots", "items": [
      { "id": 3020, "name": "Sorcerer's Shoes",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3020.png" },
      { "id": 3111, "name": "Mercury's Treads",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3111.png" },
      { "id": 3158, "name": "Ionian Boots of Lucidity","icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3158.png" },
      { "id": 3047, "name": "Plated Steelcaps",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3047.png" }
    ]},
    { "title": "Elixirs", "items": [
      { "id": 2139, "name": "Elixir of Sorcery", "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/2139.png" },
      { "id": 2138, "name": "Elixir of Iron",    "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/2138.png" },
      { "id": 2140, "name": "Elixir of Wrath",   "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/2140.png" }
    ]},
    { "title": "Trinkets", "items": [
      { "id": 3340, "name": "Stealth Ward",        "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3340.png" },
      { "id": 3364, "name": "Oracle Lens",         "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3364.png" },
      { "id": 3363, "name": "Farsight Alteration", "icon": "https://ddragon.leagueoflegends.com/cdn/16.13.1/img/item/3363.png" }
    ]}
  ]
}
```

Champion ability icons for the skill-order section (Aurora), real URLs:
- Passive "Spirit Abjuration": `https://cdn.metasrc.com/static/champions/aurora/skills/icons/aurora_passive.png`
- Q "Twofold Hex": `https://cdn.metasrc.com/static/champions/aurora/skills/icons/aurora_Q.png`
- W "Across the Veil": `https://cdn.metasrc.com/static/champions/aurora/skills/icons/aurora_W.png`
- E "The Weirding": `https://cdn.metasrc.com/static/champions/aurora/skills/icons/aurora_E.png`
- R: `https://cdn.metasrc.com/static/champions/aurora/skills/icons/aurora_R.png`

---

## 7. Arena/Mayhem augments — data shape + source

Arena and Mayhem replace part of the build with **augments**, shown as a tier list grouped by
rarity. There is **no per-champion-card overlay**; the UI just presents the champion's augment
tier list for the player to reference.

**Real extracted dataset: [`data/augments.json`](../data/augments.json) — 237 augments**, every one
with these fields (use this file to mock the augment UI with real data):
```json
{ "id": 48, "name": "Jeweled Gauntlet", "slug": "jeweledgauntlet",
  "rarity": "prismatic",            // "silver" | "gold" | "prismatic"
  "tier": "S+",                     // S+ | S | A | B | C | D
  "pickRate": 6.39,                 // percent
  "games": 1315730,
  "icon": "https://cdn.metasrc.com/static/augments/jeweledgauntlet/jeweledgauntlet_large.png",
  "desc": "Your Abilities can Critically Strike for 140 - 180% total damage. Gain 25% Crit Chance..." }
```
Counts: 90 gold, 81 silver, 66 prismatic. (~20 have a null icon — slug edge cases, minor.)
Aurora's Arena prismatic items are in [`data/aurora-arena-prismatic.json`](../data/aurora-arena-prismatic.json).

Augment data can also be cross-referenced from CommunityDragon:
`https://raw.communitydragon.org/latest/cdragon/arena/en_us.json`
Each entry looks like:
```json
{ "id": 1048, "apiName": "ARAM_JeweledGauntlet", "name": "Jeweled Gauntlet",
  "rarity": 2, "desc": "...", "iconLarge": "assets/ux/cherry/augments/icons/jeweledgauntlet_large.png" }
```
Rarity: `0`=Silver, `1`=Gold, `2`=Prismatic (plus event variants). Resolve an icon path by
prefixing `https://raw.communitydragon.org/latest/game/` (paths are lowercase), e.g.
`https://raw.communitydragon.org/latest/game/assets/ux/cherry/augments/icons/jeweledgauntlet_large.png`.

So the augment section data the UI gets is:
```json
"augments": [
  { "rarity": "prismatic", "list": [ { "id": 1048, "name": "Jeweled Gauntlet", "rarity": "prismatic", "icon": "<url>", "tier": "S", "winRate": 56.2 }, ... ] },
  { "rarity": "gold",      "list": [ ... ] },
  { "rarity": "silver",    "list": [ ... ] }
]
```
(Arena builds also include normal `itemBlocks` and a `prismaticItems` list; runes + 2 summoner
spells may still be present.)

---

## 8. Summary of every screen/section the UI must accommodate

- **Selectors**: champion search/grid, mode tabs, role selector (SR only), build-style dropdown.
- **Build stats header**: champion, tier, win/pick/ban rates, role rate, games, patch.
- **Runes**: two trees + keystone + 3 primary + 2 secondary + 3 shards (ordered).
- **Summoner spells**: 2.
- **Skill order**: priority string + 18-level grid with ability icons.
- **Items**: 7 labeled blocks (Starting, Core, Item Build Order, Slot Options, Boots, Elixirs, Trinkets).
- **Augments** (Arena/Mayhem): tier list grouped by rarity; prismatic items.
- **Optional**: matchups (strong/even/weak), recommended bans, team synergies.
- **Live client panel**: connection + phase + locked champion + auto-apply status (idle/scraping/applied/error, with what was applied to whom). Plus a manual "Apply" action.
- A **settings** area (e.g. default style, auto-apply on/off, preferred role) — fields TBD.
```
