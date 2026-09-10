# Item sets

Native `style_item_sets` gathers the applied build and every available alternate style.
`write_disk_item_sets` writes nonempty builds into League's `Config/Global/Recommended` before
match start. Recommended is the normal applied style; explicitly applying another style puts
that style first instead.

## Ordering

Exports sort applied-first, then by title and style. Only the active set has a `0` prefix on its
filename (`LanternGG-0-recommended.json`) and shop title (`0 Malzahar · Mayhem · Recommended`).
Alternatives keep their original titles and unnumbered filenames (`LanternGG-ad.json`).
This makes alphabetical file and title fallbacks agree with the priority flag. Existing high
sortrank values remain for compatibility; they do not prove which set the shop selects.
Each set has a stable `uid` scoped to champion, map and style, independent of its prefix.
All alternate styles remain separate selectable sets. Old exports are swept on the next push.
Other apps' sets are retained unless the user enables the existing cleanup option.

## Evidence and limits

On 2026-09-10, the live Malzahar Recommended file already had `priority: true` and sortrank
1000000101; AD had false and 1000000095. The user reported AD selected initially, then manually
selected Recommended and CDR. Neither switch changed the exported files or exposed a selected
set in the inspected saved shop settings. We did not discover a supported selection endpoint.
Thus the alphabetical fallback is an inference, and the numbered export is a mitigation
pending verification at the start of a subsequent game. Do not claim confirmed auto-selection
or attempt to control the running shop. No live config files were modified during this fix.

Unit tests cover all-style export, priority, alphabetical fallback, stable IDs across applied
style changes, removal of stale prefixed files, empty styles, and preserving other applications' files.
