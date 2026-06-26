// Wrapper around the WinRT (Windows.Media.Ocr) batch script. Same OS OCR
// engine the production app calls via the `windows` crate, so results match.
const { execFileSync } = require("child_process");
const path = require("path");

const OCR_PS1 = path.join(__dirname, "..", "ocr.ps1");

// OCR every PNG in `dir`. Returns a Map of filename -> recognized text.
function ocrDir(dir) {
  const out = execFileSync(
    "powershell.exe",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", OCR_PS1, "-Dir", dir],
    { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }
  );
  const map = new Map();
  for (const line of out.split(/\r?\n/)) {
    const m = line.match(/^(.+?\.png)\s*=>\s*(.*)$/);
    if (m) map.set(m[1].trim(), m[2].trim());
  }
  return map;
}

module.exports = { ocrDir };
