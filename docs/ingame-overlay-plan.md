# LanternGG - In-Game Overlay Plan (handoff)

How we extend the existing client overlay into a true **in-game** overlay: augment help via
computer vision, a tab-hold interaction model with pinnable modules, and informed (but
ToS-safe) decision support. This is a build-later plan - nothing here is implemented yet.

Pair with these memory notes (they are the source of the hard constraints below):
`blitz-reverse-engineering`, `augment-cv-ocr-findings`, `webview2-adblock-approach`.

---

## Status (as of 2026-06-26)

The groundwork is **built and compiling**; what's left is **live in-game validation** (needs a
real Arena match - couldn't be done offline).

**Done (verified offline):**
- ✅ **CV + OCR ported to Rust** - `src-tauri/src/augment_cv.rs` (geometry + rarity + matcher) and
  `augment_ocr.rs` (Windows.Media.Ocr). Verified against the same fixtures as the Node harness:
  **layout 6/6, rarity 16/16, names 17/17** - full parity. Run it:
  ```
  cd src-tauri && cargo test --test augment_cv -- --nocapture
  ```
- ✅ **`scan_augments` command** - `capture.rs` (GDI window capture) → detect → crop → OCR → match,
  returns each card's rarity + static tier/desc + on-screen rect. TS binding `scanAugments()`.
- ✅ **Overlay tracks the game window** - `overlay.rs` now prefers `League of Legends` over the
  client, emits a `context` flag, and uses zero margins in game.
- ✅ **Tab-hold + pin model** - `hotkeys.rs` (observe-only `WH_KEYBOARD_LL`: Tab=interact,
  F8=scan, never consumed) drives `overlay-interact`/`overlay-scan-request`; the overlay page
  gates hit-rects on tab-hold and draws augment chips. Pinned modules stay visible but
  click-through until Tab.
- ✅ **Automatic detection** - `auto_scan_loop` continuously detects augment screens and shows
  chips on its own (see §4.1); no manual trigger needed. F8 is just a force-rescan.
- ✅ **Debug full-screen mode** - toggle **"Test in-game overlay"** in the **main companion
  window** (or `set_overlay_debug`): the in-game overlay covers the whole primary monitor
  regardless of focused app (no League needed), and scans capture the **screen**
  (`capture_primary_monitor_bgra`). Play an **Arena VOD fullscreen** and augments are detected
  automatically. The *client* overlay is a separate thing (champ-select build preview that docks
  to the League client). "Exit debug" in the bar (or the main-window toggle) turns it off.

**Remaining (needs a live match / can't verify offline):**
- ▢ Confirm GDI `BitBlt` actually captures League's rendered surface (vs returning black). If
  black → swap `capture.rs` to Windows.Graphics.Capture (same output buffer). **This is the one
  real unknown.**
- ▢ Confirm chip anchoring lines up with the real on-screen cards (the physical→CSS `scanScale`
  math in the overlay page) and that the overlay composites over borderless League.
- ▢ Confirm the keyboard hook fires in-game under Vanguard (LL hooks are normally fine; verify).
- ▢ Auto-trigger the scan on the augment round vs F8-only (needs a Live-Client-API signal probe).
- ▢ In-game build/item reference modules (§6) - only the augment helper is wired so far.

---

## 0. The hard boundary (read first - it shapes every decision)

Riot policy + Vanguard reality, confirmed by reverse-engineering Blitz:

- **No official API for live augment offers.** The Live Client Data API
  (`https://127.0.0.1:2999/liveclientdata/*`, see [liveclient.rs](../src-tauri/src/liveclient.rs))
  does **not** expose the augments being offered. Confirmed by the `probe_augments` diagnostic.
- **Memory reading / DLL injection is how Blitz does it** - injecting into the Vanguard-protected
  `League of Legends.exe`. **Ban risk, no allow-list exists. We will NOT do this.**
- **CV+OCR is our path** and is already validated end-to-end (`tests/augments/`, run `node run.cjs`:
  layout 6/6, rarity 16/16, names 17/17). It reads augments *after* they render - a fraction of a
  second behind injection, but safe.
- **Display rules:** Riot prohibits showing **augment / Arena win rates** in any overlay, and
  prohibits **real-time suggestions based on current game state**. Only **pre-game metadata**
  (static tier lists, build data) is allowed. So in-game we may show *"this augment on screen is
  tier S, here's what it does"* but **not** *"pick this, it wins 56%"* or *"given your current
  items, buy X next."*

Net: the in-game overlay is an **information surface** (identify what's on screen + attach static
reference data), not an advisor. Everything below respects that.

---

## 1. Goal & scope

A transparent overlay over the **running game** that:

1. **Identifies augments on the augment-select screen** (Arena/Mayhem) via CV+OCR and labels each
   with its static tier + description from `data/augments.json`.
2. Surfaces **pre-game reference modules** (the champion's build/augment/item reference we already
   fetch) so the player can glance without alt-tabbing.
3. Uses a **tab-hold interaction model**: clicks pass through to the game normally; holding `Tab`
   makes overlay modules clickable. **Pinned** modules stay visible without Tab, but clicks still
   pass through them unless Tab is held.
4. Offers **clickable, read-only options** - open a build detail, switch a reference build style,
   inspect an augment - never anything that writes to the game.

---

## 2. Reuse the existing overlay infrastructure

We already have a mature overlay; this is an extension, not a rewrite.

[overlay.rs](../src-tauri/src/overlay.rs) gives us, for free:
- A single transparent, always-on-top, no-activate, tool-window webview.
- A Win32 tracker thread that positions it over a target window, shows it only while that window is
  foreground, and toggles **click-through** based on hit-rects the page reports
  (`overlay_set_hit_rects`).
- DPI-aware geometry + monitor work-area clamping emitted to the page via the `overlay-target` event.

[overlay/+page.svelte](../src/routes/overlay/+page.svelte) gives us the logo hub, options menu,
module rail, summoned panel, and the hit-rect reporting (`reportHitRects`).

### 2.1 What changes in the tracker

Today the tracker only finds `LeagueClientUx` (`pids_for(&["LeagueClientUx"])`, `overlay.rs:134`).
For in-game we add the game process:

- Track **`League of Legends`** (the game) as a second target. Borderless/fullscreen-windowed is
  required for an overlay to draw on top - document this as a setup requirement (true fullscreen
  exclusive will not composite our window; most players already use borderless).
- The overlay should know **which context it's in** - client (champ select) vs game (in-game) - and
  emit that in `overlay-target` (e.g. `"context": "client" | "game"`) so the page can switch its
  module set. The geometry math is identical; only the target HWND and the layout differ.
- Keep the idle/fast poll split (`overlay.rs:122`): 250 ms when hidden, 16 ms when shown for the
  cursor/click-through poll. The in-game fast path must stay allocation-free (no process scans in
  the 16 ms loop - same discipline already in place).

### 2.2 Fullscreen caveat

A standard always-on-top window composites over **borderless** League fine. For exclusive
fullscreen we'd need a different path (e.g. DXGI/overlay swapchain) - out of scope. Detect and
tell the user to switch to Borderless if our window never appears.

---

## 3. Interaction model: tab-hold + pinning

The behavior you described, mapped onto the existing click-through machinery.

State per module: `visible` (shown at all) and `pinned` (stays without Tab).

| Condition | Module shown? | Clicks land on module? |
|---|---|---|
| Tab held | all visible modules | **yes** (module is in hit-rects) |
| Tab released, module pinned | yes | no - passes through to game |
| Tab released, module not pinned | no (or faded peek) | no |

Implementation:

- **Global hotkey for Tab-hold.** Tab is also a game key (scoreboard), so we must not swallow it.
  Use a low-level keyboard hook (`WH_KEYBOARD_LL`) that **observes** Tab down/up and forwards a
  `overlay-interact { active: bool }` event to the page **without** consuming the key - the game
  still gets its scoreboard. (Alternative: a dedicated, rebindable modifier so we never touch Tab;
  offer this in settings for players who dislike sharing the scoreboard key.)
- **Hit-rects gate on interact state.** `reportHitRects` already collects card rects. Extend it:
  when Tab is held → report all visible module rects (interactive). When released → report only
  rects of modules that have an active affordance you *always* want clickable (probably none
  in-game) → effectively empty, so everything passes through. This reuses
  `overlay_set_hit_rects` / the cursor poll verbatim; no Rust hit-testing changes needed.
- **Pinning** is page-side state (which modules render when Tab isn't held). A pinned, unheld
  module renders but contributes no hit-rect, so it's visible-but-click-through - exactly the spec.
- Persist pin layout (which modules, where) to disk so it survives restarts (small JSON in the app
  data dir).

---

## 4. Augment CV+OCR pipeline → Rust

Port the validated Node/PowerShell harness (`tests/augments/`) into the Tauri backend.
See `augment-cv-ocr-findings` for the constants; the algorithm is settled, this is a port.

### 4.1 Trigger - automatic detection (implemented)

- **Automatic**: a background loop (`auto_scan_loop` in lib.rs) runs while the in-game/debug
  overlay is active. Each ~700 ms it captures + runs the cheap `detect_screen` (pixel sampling,
  no OCR). The instant an augment-selection screen appears it runs OCR **once** and shows the
  chips; it re-scans on change and clears when the screen disappears. OCR (the expensive step)
  runs only on change - so it's "continuous detection, on-demand OCR", not continuous OCR.
- **F8** remains a manual force-rescan (`scan_augments` command).
- Gated by `overlay::game_overlay_active()` so it only captures while the overlay is actually up.

### 4.2 Pipeline (Rust)

1. **Capture** the game window's client rect to a bitmap (`BitBlt` / Windows.Graphics.Capture).
2. **Locate cards** by fixed fractions of W/H (3-card centers X 0.315/0.499/0.684; 2-card
   0.377/0.623; name band y 0.350-0.438 - from the findings note).
3. **Rarity** from the card-frame bar average color (`R−B>20`→gold, `R−B<−10`→prismatic,
   near-grey→silver).
4. **OCR the name band** with **Windows.Media.Ocr** via the `windows` crate (the findings note
   confirms PowerShell↔Rust parity; must be classic WinRT projection, i.e. not pwsh 7).
5. **Match** name = longest dictionary entry that is a substring of normalized OCR text (fuzzy
   fallback). Prismatic cards search **augments ∪ prismatic items** (`data/augments.json` ∪
   `data/prismatic.json`); gold/silver → augments only.
6. **Emit** `[{rect, slug, name, rarity, tier, desc}]` to the overlay page, which draws a labeled
   chip anchored to each card's on-screen rect (tier badge + description on hover).

Authoritative augment list if metasrc data goes stale: Community Dragon
`cdragon/arena/en_us.json` (rarity 0/1/2 = silver/gold/prismatic).

### 4.3 What we show on the augment screen (ToS-safe)

- ✅ Augment **name**, **rarity frame**, **static tier** (S/A/B…), **description**.
- ✅ Which of the on-screen options has the highest *static* tier (a neutral highlight, not a
  win-rate-derived recommendation).
- ❌ No win-rate %. ❌ No "best for your current build" live reasoning.

---

## 5. Data sources in-game

| Need | Source | Notes |
|---|---|---|
| Augments offered | **CV+OCR** (§4) | only live source available to us |
| Gold, items, level, abilities, KDA | **Live Client Data API** `/liveclientdata/allgamedata` | already wired in [liveclient.rs](../src-tauri/src/liveclient.rs); no screen capture |
| Champion build / augment reference | homeserver build JSON (already fetched) | pre-game metadata, ToS-safe |
| Static augment tier/desc | `data/augments.json` / `data/prismatic.json` | baked + homeserver |

The Live Client Data API is the lightweight, sanctioned door for game state - prefer it over CV for
anything it exposes. CV is reserved for what the API doesn't expose (augments).

---

## 6. In-game module catalog (first pass)

All read-only, all pre-game metadata or on-screen identification:

1. **Augment helper** (augment-select only) - CV-driven chips over each card (§4.3).
2. **Build reference** - the champion's recommended items/runes/skills (the rail card we already
   render, in compact form). Switchable build *style* (read-only reference, not applied).
3. **Prismatic / item reference** (Arena) - best prismatics + per-round item options from the
   build JSON, as a pinnable cheat-sheet.
4. **Self stats peek** (optional) - gold/level from the Live Client API, purely mirroring what the
   game already shows, for a pinned glance. No derived advice.

---

## 7. Phasing

1. ✅ **Tracker → game window.** `pids_for(["League of Legends"])` + context detection in
   `overlay.rs`. (Still need to confirm it draws over borderless League live.)
2. ✅ **Tab-hold interaction.** `hotkeys.rs` low-level keyboard hook → `overlay-interact`; hit-rects
   gated on it in the overlay page.
3. ✅ **Pinning.** Page-side pinned state (pinned = visible but click-through until Tab). Persistence
   to disk still TODO.
4. ✅ **CV port - offline.** `augment_cv.rs` + `augment_ocr.rs`; parity test green (6/6, 16/16, 17/17).
5. ▢ **CV port - live.** `scan_augments` is wired and the chips render; needs a real match to confirm
   capture isn't black and anchoring is correct (the only steps that need a live game).
6. ▢ **In-game modules.** Build reference + item cheat-sheet + optional stats peek (not started).

Phases 1-4 are done. Phase 5 is code-complete but unverified live; phase 6 is future work.

---

## 8. Open decisions (need a call before/while building)

- **Tab vs dedicated modifier** for hold-to-interact. Sharing Tab is convenient but risks feeling
  off against the scoreboard; a rebindable key is safer. Default: observe-only Tab hook + a settings
  override.
- **Win-rate display** elsewhere in the app. The in-game overlay must omit augment/Arena win
  rates per policy. The *out-of-client* overlay currently shows duo-synergy win rates (pre-game
  metadata, champ select). If we want to be maximally conservative, swap those for a neutral
  synergy rank. (Flagged with the user.)
- **Auto-trigger the augment scan** vs hotkey-only - depends on whether the Live Client API gives a
  reliable "augment round now" signal. Investigate during phase 4.
- **Fullscreen mode** - borderless required; decide whether to actively detect+warn or just
  document.
