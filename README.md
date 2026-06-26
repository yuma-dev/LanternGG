# LanternGG

A native desktop **League of Legends companion** for Windows (Tauri + Svelte). Browse builds
for any champion, and — when the League client is running — see live client state and
auto-apply the matching runes, items, and summoner spells the moment you lock in.

## Features

- **Build browser** — runes, summoner spells, skill order, and labeled item blocks for any
  **champion × mode × style**. Modes: Summoner's Rift, ARAM, Arena, URF, Mayhem. Arena/Mayhem
  also show the champion's augment tier list.
- **Live client integration** — detects the running League client, mirrors its state
  (lobby / champ select / in game), and on champ-select lock auto-applies the recommended build.
  A manual "Apply / Re-apply" is always at hand.
- **Docked overlay** — a transparent, click-through overlay that docks to the client window and
  previews a champion's build the instant you hover it in champ select, before you lock. In Arena
  it surfaces read-only pick-phase intel (augments by rarity, best duo partners) since item sets
  can't be imported there.
- **In-game augment overlay** *(in progress)* — a CV+OCR scanner identifies the augments on offer
  in Arena and labels each with its rarity, tier, and description. Hold **Tab** to make overlay
  modules clickable; press **F8** to scan. Identification + static reference only — no live win
  rates or in-game suggestions.

## How it works

- **Build & augment data** comes from the LanternGG homeserver
  (`https://lantern.yuma-homeserver.online`) as ready-made JSON — no scraping in the client.
- **Icons and static data** (champions, items, spells, runes, ability icons, patch version)
  come from Riot's [Data Dragon](https://developer.riotgames.com/docs/lol#data-dragon) CDN, and
  are warmed into the WebView cache on startup so build swaps render without icon pop-in.
- The Rust backend talks to the **League Client API (LCU)** to read client state and push rune
  pages, item sets, and summoner spells.

## Development

Prerequisites: [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/),
[pnpm](https://pnpm.io/), and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```sh
pnpm install        # install dependencies
pnpm tauri dev      # run the app (Vite dev server + Tauri shell)
pnpm check          # type-check the Svelte/TypeScript frontend
pnpm tauri build    # produce a release build
```

## Tech stack

Tauri 2 · Rust · SvelteKit (Svelte 5 runes) · TypeScript · Vite · WebView2.
