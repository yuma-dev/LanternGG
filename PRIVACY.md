# LanternGG privacy policy

LanternGG has no accounts, no analytics and no telemetry. This page lists every network
connection the app makes and what it sends.

## On your own PC only

- **League client API** (`https://127.0.0.1:<port>`, credentials from the client's lockfile):
  reads your champion select, lobby and game state, and writes rune pages, item sets and
  summoner spells when you apply a build. The credentials never leave your PC and are never
  passed to the app's web UI or any server.
- **League game API** (`https://127.0.0.1:2999`): reads your champion and game time during a match.
- **Logs** are written to `%APPDATA%\gg.lantern.app\logs` and stay there unless you export them
  yourself (Settings > Diagnostics).

## LanternGG server (`lantern.x.setsu.gg`)

- **Build data**: downloads builds, augment data, the champion manifest and icons. These requests
  contain only the champion and game mode being looked up.
- **Player cards** (optional): sends the Riot IDs, teams and champions visible in your current
  lobby or game, plus your region, so the server can return those players' recent stats. Turn this
  off in **Settings > Privacy > Player-card stats from the LanternGG server**; the cards then use
  only your local match history.

Like any web server, it receives your IP address with each request.

## Riot Games

- **Data Dragon / Community Dragon** (`ddragon.leagueoflegends.com`, `raw.communitydragon.org`):
  public game data and images. No personal data is sent.
- **Riot match history** (`*.pp.sgp.pvp.net`, EUW only): when you open local match history, the
  app asks the League client for your own session token and requests your match history from
  Riot directly. The token goes only to Riot.

## Updates

- **GitHub** (`github.com/yuma-dev/LanternGG`): checks for and downloads new versions. Updates are
  verified against the public key built into the app before they are installed.

Questions: open an issue at https://github.com/yuma-dev/LanternGG/issues.
