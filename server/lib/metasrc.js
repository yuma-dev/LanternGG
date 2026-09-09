// metasrc URL building + the champion roster (from Data Dragon).
const DD = "https://ddragon.leagueoflegends.com/cdn";

async function latestVersion() {
  const vs = await fetch("https://ddragon.leagueoflegends.com/api/versions.json").then((r) => r.json());
  return vs[0];
}

// All champions as { slug, name, key, icon }. slug is the lowercased DDragon id, which is what
// metasrc uses in its URLs (aurora, monkeyking, drmundo, ...).
async function championRoster(version) {
  const v = version || (await latestVersion());
  const data = await fetch(`${DD}/${v}/data/en_US/champion.json`).then((r) => r.json());
  return Object.values(data.data).map((c) => ({
    slug: String(c.id).toLowerCase(),
    name: c.name,
    key: Number(c.key),
    icon: `${DD}/${v}/img/champion/${c.id}.png`,
  }));
}

// Build the metasrc build-page URL. v1: no lane dimension (SR resolves to the main role).
//
// metasrc moved builds from `/lol[/<mode>]/build/<slug>` to `/lol[/<mode>]/champions/<slug>/build`
// (the old form 301s to the new one AND drops the query string, so a legacy `?build=<style>` URL
// silently lands on the recommended page). Always emit the new form.
function buildUrl(slug, mode, style) {
  const path = mode === "sr" ? `/lol/champions/${slug}/build` : `/lol/${mode}/champions/${slug}/build`;
  const base = `https://www.metasrc.com${path}`;
  return style && style !== "recommended" ? `${base}?build=${style}` : base;
}

// Arena and Mayhem are augment modes with no rune page on metasrc.
function noRuneMode(mode) {
  return mode === "arena" || mode === "mayhem";
}

module.exports = { DD, latestVersion, championRoster, buildUrl, noRuneMode };
