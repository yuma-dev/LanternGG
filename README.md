# LanternGG

A desktop companion for League of Legends (Windows). It imports builds, runes, item sets and
summoner spells into the League client, and shows an in-game overlay with build modules, Arena /
ARAM Mayhem augment tiers and player cards.

Built with Tauri 2 (Rust) and Svelte 5. See [docs/README.md](docs/README.md) for the
architecture and feature specifications.

## Download

Get the installer from [Releases](https://github.com/yuma-dev/LanternGG/releases/latest). The app
updates itself from the same releases.

## What it does on your PC

- Talks to the League client and game only through their local APIs on `127.0.0.1`.
- Draws a click-through overlay window over the game. A low-level mouse hook is installed only
  while the overlay can take clicks (Tab held in game, or over the client).
- In Arena and ARAM Mayhem it captures the game window to recognise the augment choices on screen.
  This can be turned off in Settings (Overlay > Auto-detect augments).
- It does not read or modify game memory and does not automate gameplay.

## Privacy

See [PRIVACY.md](PRIVACY.md). Player-card lookups on the LanternGG server can be turned off in
Settings > Privacy.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

- Committers and reviewers: [yuma-dev](https://github.com/yuma-dev)
- Approvers: [yuma-dev](https://github.com/yuma-dev)

Release binaries are built from this repository by GitHub Actions
([.github/workflows/release.yml](.github/workflows/release.yml)), and every signing request is
approved manually.

Privacy: see [PRIVACY.md](PRIVACY.md).

## Development

```sh
pnpm install
pnpm tauri dev
```

See [docs/development.md](docs/development.md).

## License

[MIT](LICENSE)
