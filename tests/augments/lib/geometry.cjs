// Card geometry for the Arena augment / prismatic-item selection screens.
//
// Coordinates are stored as fractions of the frame so they scale to any
// resolution. The reference values were measured from 1920x1080 footage by
// scanning for the bright card frame bars (see derivation in README).
//
// The UI centers cards horizontally, so card X scales with width and the name
// band Y scales with height.

// 3-card augment / prismatic-item selection: card centers as fraction of width.
const LAYOUT_3 = {
  id: "3card",
  centersX: [605 / 1920, 958 / 1920, 1313 / 1920], // 0.315, 0.499, 0.684
  halfW: 150 / 1920,
};

// 2-card "level up / replace augment" screen: wider, more spread.
const LAYOUT_2 = {
  id: "2card",
  centersX: [723 / 1920, 1196 / 1920], // 0.377, 0.623
  halfW: 142 / 1920,
};

// Name band (shared by both layouts) as fraction of height.
const NAME_TOP = 378 / 1080; // 0.350
const NAME_H = 95 / 1080; // 0.088
// Vertical span over which to sample the frame color (avoids icon/text rows).
const FRAME_Y0 = 140 / 1080;
const FRAME_Y1 = 700 / 1080;

function cardBox(layout, slot, W, H) {
  const cx = layout.centersX[slot] * W;
  const hw = layout.halfW * W;
  return {
    left: Math.round(cx - hw),
    right: Math.round(cx + hw),
    cx: Math.round(cx),
  };
}

// Name crop rectangle for OCR: centered on the card, full card width + margin.
function nameRect(layout, slot, W, H) {
  const cx = layout.centersX[slot] * W;
  const hw = layout.halfW * W + 10; // small margin so edge glyphs aren't clipped
  const x = Math.round(cx - hw);
  const w = Math.round(hw * 2);
  const y = Math.round(NAME_TOP * H);
  const h = Math.round(NAME_H * H);
  return { x, y, w, h };
}

// Columns (x) to sample the vertical frame bars of a card, and the y range.
function frameSample(layout, slot, W, H) {
  const { left, right } = cardBox(layout, slot, W, H);
  const cols = [left + 1, left + 2, left + 3, right - 3, right - 2, right - 1];
  return { cols, y0: Math.round(FRAME_Y0 * H), y1: Math.round(FRAME_Y1 * H) };
}

module.exports = { LAYOUT_3, LAYOUT_2, cardBox, nameRect, frameSample };
