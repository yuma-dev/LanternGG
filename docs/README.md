# Documentation index

Read the relevant feature contract before editing. Specifications are updated in the same change as code; validation and remaining limits belong with the feature, and version changes belong in the change log.

| Document | Purpose |
| --- | --- |
| [Development runtime](development.md) | Dev-server file watching, generated-output exclusions and CPU measurements |
| [Player cards](player-cards.md) | Visible roster, homeserver stream, native SGP bridge, worker analysis, merge rules, live validation |
| [Item sets](item-sets.md) | Shop export ordering, default style and live validation limits |
| [Changes](changes.md) | Desktop release versions and behavior changes |
| [UI data contract](ui-data-contract.md) | Build data, assets, and frontend data conventions |
| [Personal match history](match-history-spec.md) | Local SQLite history and profile statistics |
| [Logging](logging.md) | Diagnostic pipeline and privacy boundaries |
| [In-game overlay](ingame-overlay-plan.md) | Overlay scope and implementation plan |
| [Scraping](scraping-spec.md) | Historical scraping specification |
| [Bundled server](../server/README.md) | Older bundled build-data server; live match scanning lives in the separate homeserver checkout |

The live homeserver reference used for player cards is `Z:/lantern-server/docs/DESKTOP-MATCH-INTELLIGENCE.md`, with `MATCH-SCAN-API.md` and `examples/match-scan-client.js` beside it. The desktop-specific contract below remains available without that network drive.
