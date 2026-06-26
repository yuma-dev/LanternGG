// Single source of truth for the LanternGG homeserver (the app's build-data + mirrored-asset
// host). Build/augment JSON is fetched in Rust; the frontend only needs the base for the
// mirrored augment icons it renders directly.
export const DATA_BASE = "https://lantern.yuma-homeserver.online";

/** Homeserver URL for a mirrored Arena augment icon, by augment slug. */
export const augmentIcon = (slug: string) => `${DATA_BASE}/assets/augments/${slug}.png`;

/**
 * Data Dragon internal champion id ("Aatrox", "MasterYi") parsed from a champion square-icon
 * URL (".../img/champion/Aatrox.png"). Used to look up per-champion ability icons.
 */
export const championInternal = (icon: string | null | undefined): string =>
  icon?.match(/\/champion\/([^/.]+)\.png/)?.[1] ?? "";
