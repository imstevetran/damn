// The page's service worker (damn.json: ui.browser.offline). It keeps this
// build's files, so the app opens with no network after its first visit.
// Online, a page always comes from the network, so a new version shows at the
// next load; one version's files are never mixed with another's.
// Each file's address and, for a script, its hash; the page's own is "".
const FILES = __FILES__, APP = "__APP__", VERSION = "__VERSION__", PATHS = __PATHS__;
const PAGES = new Set(__PAGES__);
const home = new URL("./", self.location).href;
const PREFIX = "damn-offline:" + home + ":";
const at = (f) => new URL(f, home).href;
const paths = new Set(FILES.map(([f]) => f.replace(/\?.*/, "")));
// The folders' pages: "" is the site's own, "es/" a language's.
const pages = [...paths].filter((f) => f === "" || f.endsWith("/"));

// The build's own hash of a file (compile.rs, content_hash), whose last 40
// bits a number holds exactly.
const hashOf = (bytes) => {
  let h = 0xe484222325;
  for (const b of new Uint8Array(bytes)) h = ((h - (h % 256) + ((h % 256) ^ b)) * 0x1b3) % 0x10000000000;
  return h.toString(16).padStart(10, "0");
};

self.addEventListener("install", (e) => e.waitUntil((async () => {
  // All of them, or this version isn't installed and the last one stays.
  const cache = await caches.open(PREFIX + VERSION);
  let next = 0;
  await Promise.all(Array.from({ length: 6 }, async () => {
    while (next < FILES.length) {
      const [file, hash] = FILES[next++], url = at(file);
      const r = await fetch(url, { cache: "no-cache" });
      if (!r.ok) throw new Error(url + ": " + r.status);
      // The site changed meanwhile: its new sw.js keeps that version.
      if (PAGES.has(file) ? !(await r.clone().text()).includes(APP) : hash && hashOf(await r.clone().arrayBuffer()) !== hash) throw new Error(url + " is another version's");
      // (A page can't be answered with a reply that was redirected.)
      await cache.put(url, r.redirected ? new Response(r.body, { headers: r.headers }) : r);
    }
  }));
})()));

// It takes over once no page runs the last version, whose files then go.
self.addEventListener("activate", (e) => e.waitUntil((async () => {
  for (const name of await caches.keys()) if (name.startsWith(PREFIX) && name !== PREFIX + VERSION) await caches.delete(name);
})()));

const cached = async (url, any) => (await caches.open(PREFIX + VERSION)).match(url, { ignoreSearch: any === true });

self.addEventListener("fetch", (e) => {
  const r = e.request;
  if (r.method !== "GET" || r.headers.has("range") || !r.url.startsWith(home)) return;
  const url = new URL(r.url);
  url.hash = "";
  let name = url.pathname.slice(new URL(home).pathname.length);
  try { name = decodeURIComponent(name); } catch (err) { return; }
  if (r.mode === "navigate") {
    const path = name.replace(/(^|\/)index\.html$/, "$1");
    const own = paths.has(path);
    // A screen's path (example.com/es/house/3) is its language's page.
    const page = own ? path : PATHS && !/\.[^/]*$/.test(path) ? pages.filter((p) => path.startsWith(p) || path + "/" === p).pop() : undefined;
    if (page === undefined) return;
    e.respondWith((async () => {
      const last = () => cached(at(page), true);
      const net = fetch(r);
      // On a network that hardly answers, the kept page after 3 seconds.
      const slow = own ? new Promise((ok) => setTimeout(async () => { const c = await last(); if (c) ok(c); }, 3000)) : null;
      try {
        const got = await (slow ? Promise.race([net, slow]) : net);
        return got.status >= 500 ? (await last()) || got : got;
      } catch (err) {
        net.catch(() => {});
        const c = await last();
        if (c) return c;
        throw err;
      }
    })());
    return;
  }
  if (!paths.has(name)) return;
  e.respondWith((async () => {
    // A name with its content's hash (app.js?v=1a2b) never changes.
    if (url.searchParams.has("v")) return (await cached(url.href)) || fetch(r);
    try { return await fetch(r); } catch (err) {
      const c = await cached(url.href, true);
      if (c) return c;
      throw err;
    }
  })());
});
