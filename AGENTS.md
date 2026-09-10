# LanternGG project guidance

Read [docs/README.md](docs/README.md) first, then the specification for the area being changed.
Documentation describes shipped behavior and records decisions, contracts, validation, and known limits.
Update the relevant document with implementation changes; add new feature documents to the index.

- Desktop: Svelte 5 / Tauri 2. Native code owns League credentials; never expose them to the renderer or homeserver.
- Player cards: [docs/player-cards.md](docs/player-cards.md). The separate homeserver checkout is a reference, not this desktop's deploy target.
- Keep local and public statistics separate; never manufacture missing performance data or confirmed parties.
- Run `npm run check`, `npm run build`, and relevant Rust / feature tests before finishing.
- Bump `package.json` after changes, run `npm run version:sync`, and record the release in [docs/changes.md](docs/changes.md).
- Recommend a different approach when a proposed design conflicts with observed data or platform behavior.
