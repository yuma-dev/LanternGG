// Data Dragon enrichment: resolves item / rune / spell names + icon URLs from numeric ids.
// Fetched once (latest patch) and cached; exposed as a reactive object so the UI re-renders
// when it finishes loading.

const DD = "https://ddragon.leagueoflegends.com/cdn";

export interface Perk {
  id: number;
  key: string;
  icon: string;
  name: string;
}
export interface RuneStyle {
  id: number;
  key: string;
  icon: string;
  name: string;
  slots: { runes: Perk[] }[];
}

export interface AbilityIcons {
  passive: string;
  Q: string;
  W: string;
  E: string;
  R: string;
}

class LolData {
  version = $state("16.13.1");
  ready = $state(false);
  items = new Map<number, string>(); // id -> name
  spells = new Map<string, { name: string; file: string }>(); // internal -> display + icon file
  spellsByKey = new Map<number, string>(); // numeric spell key (e.g. 4 = Flash) -> internal id
  perks = new Map<number, Perk>(); // perk id -> perk
  styles = new Map<number, RuneStyle>(); // style id -> tree
  // Per-champion ability icons (passive/Q/W/E/R), keyed by Data Dragon internal id. Loaded on
  // demand from the champion detail JSON (metasrc no longer supplies skill icons).
  abilities = $state<Record<string, AbilityIcons>>({});
  #abilityLoading = new Set<string>();

  /** Ability-icon URLs for a champion's Data Dragon internal id, if already loaded. */
  abilityIcons(internal: string): AbilityIcons | undefined {
    return this.abilities[internal];
  }

  /** Lazily fetch a champion's ability icons from Data Dragon; safe to call repeatedly. */
  async ensureAbilities(internal: string): Promise<void> {
    if (!internal || this.abilities[internal] || this.#abilityLoading.has(internal)) return;
    this.#abilityLoading.add(internal);
    try {
      const v = this.version;
      const j = await fetch(`${DD}/${v}/data/en_US/champion/${internal}.json`).then((r) => r.json());
      const c = j?.data?.[internal];
      if (!c) return;
      const spell = (i: number) => `${DD}/${v}/img/spell/${c.spells?.[i]?.image?.full ?? ""}`;
      this.abilities = {
        ...this.abilities,
        [internal]: {
          passive: `${DD}/${v}/img/passive/${c.passive?.image?.full ?? ""}`,
          Q: spell(0),
          W: spell(1),
          E: spell(2),
          R: spell(3),
        },
      };
    } catch (e) {
      console.error("[lol] ability icons load failed", internal, e);
    } finally {
      this.#abilityLoading.delete(internal);
    }
  }

  itemIcon(id: number) {
    return `${DD}/${this.version}/img/item/${id}.png`;
  }
  itemName(id: number) {
    return this.items.get(id) ?? `Item ${id}`;
  }
  spellView(internal: string) {
    const s = this.spells.get(internal);
    return {
      name: s?.name ?? internal.replace(/^Summoner/, ""),
      icon: `${DD}/${this.version}/img/spell/${s?.file ?? internal + ".png"}`,
    };
  }
  /** Resolve a summoner-spell icon from its numeric id (as stored in match history). */
  spellIconById(key: number): string | null {
    const internal = this.spellsByKey.get(key);
    if (!internal) return null;
    return this.spellView(internal).icon;
  }
  /** Data Dragon profile-icon URL for a numeric profileIconId. */
  profileIcon(id: number | null | undefined): string | null {
    if (id == null) return null;
    return `${DD}/${this.version}/img/profileicon/${id}.png`;
  }
  /** Champion square-icon URL from a Data Dragon internal id ("Aatrox"). */
  championIcon(internal: string): string {
    return `${DD}/${this.version}/img/champion/${internal}.png`;
  }
  perkIcon(id: number) {
    const p = this.perks.get(id);
    return p ? `${DD}/img/${p.icon}` : null;
  }
  styleIcon(id: number) {
    const s = this.styles.get(id);
    return s ? `${DD}/img/${s.icon}` : null;
  }
  styleName(id: number) {
    return this.styles.get(id)?.name ?? "";
  }
}

export const lol = new LolData();

// Stat shards aren't in runesReforged; the standard three rows (offense / flex / defense).
export interface Shard {
  id: number;
  name: string;
  icon: string;
}
// Stat-shard icons from Riot's Data Dragon (not metasrc) - perk-image stat-mod files.
const STAT_ICON: Record<number, string> = {
  5008: "StatModsAdaptiveForceIcon.png",
  5005: "StatModsAttackSpeedIcon.png",
  5007: "StatModsCDRScalingIcon.png", // ability haste
  5010: "StatModsMovementSpeedIcon.png",
  5001: "StatModsHealthScalingIcon.png",
  5011: "StatModsHealthPlusIcon.png", // flat health
  5013: "StatModsTenacityIcon.png",
};
const shard = (id: number, _slug: string, name: string): Shard => ({
  id,
  name,
  icon: `${DD}/img/perk-images/StatMods/${STAT_ICON[id] ?? "StatModsAdaptiveForceIcon.png"}`,
});
export const SHARD_ROWS: Shard[][] = [
  [shard(5008, "adaptive-force", "Adaptive Force"), shard(5005, "attack-speed", "Attack Speed"), shard(5007, "ability-haste", "Ability Haste")],
  [shard(5008, "adaptive-force", "Adaptive Force"), shard(5010, "move-speed", "Move Speed"), shard(5001, "health-scaling", "Health Scaling")],
  [shard(5011, "health", "Health"), shard(5013, "tenacity-and-slow-resist", "Tenacity & Slow Resist"), shard(5001, "health-scaling", "Health Scaling")],
];

let loading: Promise<void> | null = null;

export function ensureLol(): Promise<void> {
  if (loading) return loading;
  loading = load();
  return loading;
}

async function load() {
  try {
    const versions: string[] = await fetch(
      "https://ddragon.leagueoflegends.com/api/versions.json",
    ).then((r) => r.json());
    const v = versions[0] ?? "16.13.1";
    lol.version = v;

    const [items, spells, runes] = await Promise.all([
      fetch(`${DD}/${v}/data/en_US/item.json`).then((r) => r.json()),
      fetch(`${DD}/${v}/data/en_US/summoner.json`).then((r) => r.json()),
      fetch(`${DD}/${v}/data/en_US/runesReforged.json`).then((r) => r.json()),
    ]);

    for (const [id, info] of Object.entries<any>(items.data ?? {})) {
      lol.items.set(Number(id), info.name);
    }
    for (const [internal, info] of Object.entries<any>(spells.data ?? {})) {
      lol.spells.set(internal, { name: info.name, file: info.image?.full ?? internal + ".png" });
      const key = Number(info.key);
      if (Number.isFinite(key)) lol.spellsByKey.set(key, internal);
    }
    for (const style of runes as RuneStyle[]) {
      lol.styles.set(style.id, style);
      for (const slot of style.slots) for (const p of slot.runes) lol.perks.set(p.id, p);
    }
    lol.ready = true;
    // Background, non-blocking: pull every champion's ability icons (one championFull.json
    // instead of 170 per-champ fetches) and warm the WebView image cache with ALL Data Dragon
    // icons, so build swaps render instantly with no icon pop-in.
    void primeAbilitiesAndWarm(v);
  } catch (e) {
    console.error("[lol] static data load failed", e);
    // Mark ready anyway so the UI renders with icon-only fallbacks.
    lol.ready = true;
  }
}

let warmed = false;

/**
 * Load every champion's ability icons in a single request, then preload all Data Dragon icon
 * URLs (champions, items, spells, runes, shards, abilities) into the WebView cache. Idempotent
 * per webview; runs once after static data is ready.
 */
async function primeAbilitiesAndWarm(v: string): Promise<void> {
  if (warmed) return;
  warmed = true;

  const champions: string[] = [];
  try {
    const full = await fetch(`${DD}/${v}/data/en_US/championFull.json`).then((r) => r.json());
    const data: Record<string, any> = full?.data ?? {};
    const next: Record<string, AbilityIcons> = {};
    for (const [internal, c] of Object.entries<any>(data)) {
      champions.push(internal);
      const spell = (i: number) => `${DD}/${v}/img/spell/${c.spells?.[i]?.image?.full ?? ""}`;
      next[internal] = {
        passive: `${DD}/${v}/img/passive/${c.passive?.image?.full ?? ""}`,
        Q: spell(0),
        W: spell(1),
        E: spell(2),
        R: spell(3),
      };
    }
    lol.abilities = { ...lol.abilities, ...next }; // all champions' abilities now resident
  } catch (e) {
    console.error("[lol] championFull load failed (ability icons fall back to on-demand)", e);
  }

  // Every icon URL the UI can render, deduped.
  const urls = new Set<string>();
  for (const internal of champions) urls.add(`${DD}/${v}/img/champion/${internal}.png`);
  for (const id of lol.items.keys()) urls.add(`${DD}/${v}/img/item/${id}.png`);
  for (const s of lol.spells.values()) urls.add(`${DD}/${v}/img/spell/${s.file}`);
  for (const p of lol.perks.values()) urls.add(`${DD}/img/${p.icon}`);
  for (const s of lol.styles.values()) urls.add(`${DD}/img/${s.icon}`);
  for (const row of SHARD_ROWS) for (const sh of row) urls.add(sh.icon);
  for (const a of Object.values(lol.abilities)) {
    urls.add(a.passive);
    urls.add(a.Q);
    urls.add(a.W);
    urls.add(a.E);
    urls.add(a.R);
  }
  await preloadImages([...urls], 12);
}

/** Preload image URLs into the WebView cache with bounded concurrency. */
function preloadImages(urls: string[], concurrency: number): Promise<void> {
  if (typeof Image === "undefined" || urls.length === 0) return Promise.resolve();
  return new Promise((resolve) => {
    let i = 0;
    let active = 0;
    let done = 0;
    const pump = () => {
      if (i >= urls.length && active === 0) {
        console.log(`[lol] warmed ${done}/${urls.length} Data Dragon icons`);
        return resolve();
      }
      while (active < concurrency && i < urls.length) {
        const img = new Image();
        const settle = () => {
          active--;
          done++;
          pump();
        };
        img.onload = settle;
        img.onerror = settle;
        img.src = urls[i++];
        active++;
      }
    };
    pump();
  });
}
