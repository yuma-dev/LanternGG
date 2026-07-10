#!/usr/bin/env node
// Tiny static file server for the scraped data, with permissive CORS so the desktop app
// (a different origin) can fetch it. For production you can equally point Caddy/nginx at
// the OUT dir - this is just a zero-dependency convenience.
//
//   node serve.js            # serves ./data on :8787
//   PORT=9000 OUT=/srv/lantern/data node serve.js
const http = require("http");
const fs = require("fs");
const path = require("path");

const OUT = process.env.OUT || path.join(__dirname, "data");
const PORT = Number(process.env.PORT || 8787);

const server = http.createServer((req, res) => {
  res.setHeader("Access-Control-Allow-Origin", "*");
  // Map the URL path to a file under OUT, blocking traversal.
  const rel = decodeURIComponent((req.url || "/").split("?")[0]).replace(/^\/+/, "");
  const file = path.join(OUT, rel === "" ? "manifest.json" : rel);
  if (!file.startsWith(OUT)) { res.writeHead(403).end(); return; }
  fs.readFile(file, (err, buf) => {
    if (err) { res.writeHead(404, { "Content-Type": "application/json" }).end('{"error":"not found"}'); return; }
    res.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "public, max-age=300" });
    res.end(buf);
  });
});

server.listen(PORT, () => console.log(`[serve] ${OUT} -> http://0.0.0.0:${PORT}`));
