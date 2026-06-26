// One-off: attach to the running Chrome and dump a build page's structure, to see why some
// style pages yield no item blocks.  node diag.js "<url>"
const { chromium } = require("playwright");
(async () => {
  const b = await chromium.connectOverCDP("http://127.0.0.1:9222");
  const page = await b.contexts()[0].newPage();
  await page.goto(process.argv[2], { waitUntil: "domcontentloaded" });
  await new Promise((r) => setTimeout(r, 6000));
  await page.evaluate(() => { window.scrollTo(0, document.body.scrollHeight); window.scrollTo(0, 0); });
  await new Promise((r) => setTimeout(r, 2500));
  const info = await page.evaluate(() => {
    const ap = (n) => n.getAttribute("src") || n.getAttribute("data-src") || n.getAttribute("xlink:href") || n.getAttribute("data-xlink-href") || "";
    const itemImgs = [...document.querySelectorAll("img,image")].filter((n) => /static\/items\//.test(ap(n))).length;
    const heads = [...document.querySelectorAll("h1,h2,h3,h4")].map((h) => (h.textContent || "").replace(/\s+/g, " ").trim()).filter(Boolean).slice(0, 30);
    return { url: location.href, title: document.title, itemImgs, heads };
  });
  console.log(JSON.stringify(info, null, 1));
  await page.close();
  process.exit(0);
})();
