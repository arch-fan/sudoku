// Offline support and fast starts.
//
// - Trunk's content-hashed files (sudoku-web-<hash>.js / _bg.wasm) never change, so
//   they're served cache-first: a cold start of the installed app doesn't wait for
//   the network to hand over megabytes of wasm it already has.
// - Everything else (index.html, manifest, icons) is network-first so a new build
//   shows up on the next launch when online, with the cache as the offline fallback.
//   A slow network (bad signal) falls back to the cache after a short timeout.
const CACHE = "sudoku-v2";
const SHELL = ["./", "./index.html", "./manifest.webmanifest", "./icons/apple-touch-icon.png", "./icons/icon-192.png", "./icons/icon-512.png"];
const HASHED = /-[0-9a-f]{16}(_bg)?\.(js|wasm)$/;

// The build files index.html points at. On a first visit the page fetched them before
// this worker existed, so they sit in the HTTP cache but not in ours: without this the
// app could only start offline after a second launch with a connection.
async function precacheBuild(cache) {
  const res = await fetch("./index.html", { cache: "no-cache" });
  if (!res.ok) return;
  const html = await res.clone().text();
  await cache.put("./index.html", res);
  const files = new Set(html.match(/sudoku-web-[0-9a-f]{16}(?:_bg)?\.(?:js|wasm)/g) || []);
  await Promise.all([...files].map(async (file) => {
    if (!(await cache.match("./" + file))) await cache.add("./" + file);
  }));
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE)
      .then(async (cache) => {
        await cache.addAll(SHELL);
        await precacheBuild(cache).catch(() => {}); // best effort: fetches fill it in later
      })
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

function timeout(ms) {
  return new Promise((_, reject) => setTimeout(() => reject(new Error("timeout")), ms));
}

// Stores a fresh copy and, for a hashed build file, drops older builds of it.
async function store(req, res) {
  const cache = await caches.open(CACHE);
  await cache.put(req, res);
  const path = new URL(req.url).pathname;
  if (!HASHED.test(path)) return;
  const kind = path.endsWith(".wasm") ? ".wasm" : ".js";
  for (const old of await cache.keys()) {
    const p = new URL(old.url).pathname;
    if (p !== path && HASHED.test(p) && p.endsWith(kind)) await cache.delete(old);
  }
}

async function cacheFirst(event, req) {
  const hit = await caches.match(req);
  if (hit) return hit;
  const res = await fetch(req);
  if (res.ok) event.waitUntil(store(req, res.clone()));
  return res;
}

async function networkFirst(event, req) {
  // Kept going after the timeout: a late answer still refreshes the cache.
  const network = fetch(req).then((res) => {
    if (res.ok) event.waitUntil(store(req, res.clone()));
    return res;
  });
  network.catch(() => {});
  try {
    return await Promise.race([network, timeout(3000)]);
  } catch (e) {
    const hit = await caches.match(req, { ignoreSearch: req.mode === "navigate" });
    if (hit) return hit;
    if (req.mode === "navigate") {
      const shell = await caches.match("./index.html");
      if (shell) return shell;
    }
    // Nothing cached to fall back on: a slow answer beats none.
    return network.catch(() => Response.error());
  }
}

self.addEventListener("fetch", (event) => {
  const req = event.request;
  const url = new URL(req.url);
  if (req.method !== "GET" || url.origin !== self.location.origin) return;
  // Trunk's live-reload websocket / dev endpoints.
  if (url.pathname.startsWith("/.well-known/trunk")) return;

  event.respondWith(HASHED.test(url.pathname) ? cacheFirst(event, req) : networkFirst(event, req));
});
