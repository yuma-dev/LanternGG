# Changes

## 0.15.6 - 2026-12-14

- In-game FPS: the Live Client API (served by the game process itself on `127.0.0.1:2999`) got a new TCP+TLS connection on every request, about 1.7 per second for the whole match (`/allgamedata` every 1.5 s plus `/gamestats` every second). `liveclient.rs` now keeps one shared keep-alive client, the champion loop fetches `/allgamedata` only until the champion is known and then probes `/gamestats` every 3 s, and `gameplay_started` latches once the game clock runs. Measured in game: 0 `TIME_WAIT` sockets to port 2999 (was ~194) and hitches over 20 ms down from 98 to 68 per minute.
- Open source under the MIT license (`LICENSE`). Added `README.md` with a code signing policy and `PRIVACY.md` listing every network connection. The installer shows a privacy notice and the license.
- New setting, Settings > Privacy > "Player-card stats from the LanternGG server" (on by default). Off: the visible roster is never sent to the server and the cards use only local match history.
- The exe now carries real publisher metadata (company `yuma`, copyright, description) instead of the Tauri template defaults. Windows Defender's cloud model had quarantined unsigned builds as `Trojan:Win32/Bearfoos.A!ml`.
- Added `.github/workflows/release.yml`: builds the release on GitHub Actions and, once the SignPath Foundation project is approved, Authenticode-signs the exe before bundling the installer.
- Known issue: player cards still create a new League client connection on every 1 s roster poll in game (`player_cards.rs` `connection()`), about 3 new TLS connections per second to `LeagueClient`.

## 0.15.5 - 2026-12-11

- The data server moved from `lantern.yuma-homeserver.online` to `lantern.x.setsu.gg`. Builds, the champion manifest, augment tier lists and icons, and player-card scans now load from the new host; earlier versions cannot reach any server data until they update.

## 0.15.4 - 2026-12-06

- Main-thread CPU in game (profiled at ~45% of a core, almost all kernel time): every Tauri window getter (`hwnd()`, `scale_factor()`), `emit` and `set_always_on_top` called from the 16 ms tracker posts a user event to tao's event loop, and tao answers each wakeup with a full `RedrawWindow(RDW_INTERNALPAINT)` → `WM_PAINT` → `DefWindowProc` round. The tracker now caches the overlay HWND and uses direct Win32 calls (`IsWindowVisible`, `GetWindowLongPtrW`, `GetDpiForWindow`), emits `overlay-target` only on change with a 1 s keepalive, and re-asserts topmost every ~2 s instead of 4 times a second.
- The low-level mouse hook is installed only while the overlay can take clicks (client overlay, or Tab held in game). Before, every mouse event system-wide went through Lantern's hook thread for the whole match.
- The overlay page's diagnostic rAF counter uses one probe per 3 s heartbeat instead of a permanent `requestAnimationFrame` loop that kept the full-screen webview producing frames at display rate.
- The main window pauses all CSS animations while it is not focused. With occlusion throttling disabled app-wide (needed for the overlay), the infinite "In Game" status-dot pulse kept the hidden window compositing at the display rate for the whole match: ~27% of a core in the WebView2 GPU process plus ~6% renderer, measured to drop to ~0% when paused.
- The overlay's apply-button glow ring runs 4 cycles instead of looping forever.
- Process lookups use one Toolhelp snapshot (`procs.rs`) instead of `sysinfo` refreshing every process on the machine across a rayon pool. That full refresh ran from the overlay tracker (twice every 2 s), every augment auto-scan (every 350 ms) and each LCU discovery, and profiled at up to ~70% of a core over 18 threads.
- The overlay tracker refreshed the League pid sets on every 250 ms tick whenever League was not running (two process scans per tick); it now refreshes every 2 s with one snapshot for both sets.
- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` already in the environment is now appended to Lantern's own flags instead of being overwritten (e.g. `--remote-debugging-port=9229` for CDP profiling).

## 0.15.3 - 2026-12-06

- In-game FPS: stop forcing League onto the composited present path for the whole match. Earlier versions wrote per-exe `DISABLEDXMAXIMIZEDWINDOWEDMODE` and `SwapEffectUpgradeEnable=0` flags that persisted even with Lantern closed and cost FPS and frame pacing on every movement; this version removes only those tokens (other user flags kept), effective on the next game launch.
- The flip breaker now forces composition only while the overlay has something to show (Tab held or augment chips on screen) instead of the entire time the in-game overlay is up.
- Augment auto-scan runs only in Arena and ARAM Mayhem (or debug mode). Other modes no longer capture the game window with PrintWindow about three times a second.
- Fixed the tracker emitting `overlay-target` every 16 ms: the condition compared `last_geom` after assigning it, so it was always true. It now emits on geometry change or every fourth tick.
- Known trade-off: if Windows grants League independent flip, pinned modules are not visible until Tab is held.

## 0.15.2 - 2026-09-10

- Prefix only the active item set with `0`; leave alternative set names and filenames unnumbered.

## 0.15.1 - 2026-09-10

- Number item-set filenames and shop titles with the applied build first, avoiding AD-first alphabetical fallback while retaining every style. Add stable set IDs. Initial shop selection still needs a next-game check.

## 0.15.0 - 2026-09-10

- Desktop player cards now rest as a compact roster rail: summoner icon, picked champion, party mark, win rate and KDA per row, with the full card opening on hover or focus.
- Removed the panel behind the Tab overlay roster so gameplay stays visible between cards, and dropped every shadow drawn outside a card.
- Removed the section title bar, queue label, party legend and collapse control from both places; the team rules are the only framing, and the refresh control moved onto the first rule.
- Removed the provenance footer from the card; the stat rows already name their source on hover.
- Redesigned the card around the player's own summoner icon, a team accent ring, two headline numbers, and a labelled stat list whose values are visible without hovering.
- Replaced the party dots with a glyph whose shape carries the group size, next to a Duo/Trio/Squad/Five stack label.
- Removed the physical/magic/true damage split from the card; the sampled ratio described the games played rather than the champion in front of the player.
- Shortened every hover explanation and removed the remaining em and en dashes from the feature and the documentation.
- Roster identities now carry `profileIconId` and `summonerLevel` from the summoner record the roster read already performs.

## 0.14.5 - 2026-09-10

- Excluded generated build output and preview artifacts from both frontend development watchers, fixing a measured idle Vite CPU spike caused by repeated Windows filesystem notifications.

## 0.14.4 - 2026-09-09

- Hide player cards before queueing; automatically deselect Players after loading while allowing manual reopening.
- Detect gameplay via the local game clock rather than the shared loading/InProgress phase.
- Poll champion select at 500 ms, show pick intent, retain stats during swaps, and debounce only public champion enrichment.
- Reuse lockfile discovery paths and parallelize independent local metadata calls. No homeserver contract changes.

## 0.14.3 - 2026-09-09

- Darkened player-card artwork uniformly to 80% brightness while preserving text, icons and stat contrast.

## 0.14.2 - 2026-09-09

- Zoomed the original loading-screen artwork to 112% to crop out its shaded edges.

## 0.14.1 - 2026-09-09

- Removed player-card bottom stripes and visible champion-name labels.
- Removed card shadows, softened the artwork fade, and centered champion icons independently of rank/mastery text.

## 0.14.0 - 2026-09-09

- Rebuilt player cards with champion artwork, compact evidence pills, rank/mastery badges, damage composition, and hover details.
- Added colored duo/trio/squad clues with shared-member highlighting and separate ally/opponent accents.
- Made Players the default Tab overlay during loading and gameplay, with Build retaining the existing modules.
- Share revisioned display snapshots from the desktop to the overlay without a second history scan; preserve teammates through an empty GameStart handoff.
- Added a desktop/loading browser demo and regression coverage for damage samples, historical group membership and loading transitions.

## 0.13.0 - 2026-09-09

- Added collapsible visible-player stat cards during lobby, champion select, and active matches.
- Stream public profile, rank, mastery, history and roster findings from the homeserver; preserve partial sections and label dated public samples.
- Automatically load EUW Mayhem history through native SGP calls: fair 20+10 pagination, three-request limit, account-scoped caches and credential isolation.
- Analyze validated local samples in a worker: KDA, wins, champions, augments, damage, metric availability, frequent teammates, historical groups and tied roster leaders.
- Prevent stale scans and empty public Mayhem snapshots from overwriting valid local results.
- Discover the League lockfile through Riot's installed-client registry when the UX process exits during a game or an elevated client hides its executable path.
- Added payload fixtures, stream/analysis tests, native and explicit live tests, and a browser fixture preview.
- Live EUW verification: all ten players resolved; own and other-player histories paginated to 30 unique matches with no rejected records. Latest matches matched LCU history for both targets.
