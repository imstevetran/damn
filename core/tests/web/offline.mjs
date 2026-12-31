// node offline.mjs CHROME PROFILE_DIR ONE TWO GONE: a page's service worker
// (ui.browser.offline), over three builds of it: the first, a new version,
// and one that gives offline up. The server is stopped to be offline.
// Prints what the page shows at each step.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { readFileSync, existsSync, statSync } from "node:fs";
import { join, extname } from "node:path";

const [chrome, profile, ...builds] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let site = builds[0], server, port = 0, slow = false;
const types = { ".html": "text/html", ".js": "text/javascript", ".svg": "image/svg+xml" };
const online = () => new Promise((ok) => {
  server = createServer(async (req, res) => {
    const path = decodeURIComponent(req.url.split("?")[0]);
    let file = join(site, path);
    if (path === "/api") return res.end("from the server");
    if (!existsSync(file) || statSync(file).isDirectory()) file = path.includes(".") ? null : join(site, "index.html");
    if (slow && file && file.endsWith("index.html")) await sleep(8000);
    if (!file) { res.statusCode = 404; return res.end(); }
    res.setHeader("content-type", types[extname(file)] || "application/octet-stream");
    res.end(readFileSync(file));
  }).listen(port, "127.0.0.1", () => { port = server.address().port; ok(); });
});
const offline = () => new Promise((ok) => { server.close(ok); server.closeAllConnections(); });
await online();
// (A new profile would ask the Mac for a keychain, in a dialog on the user's screen.)
const proc = spawn(chrome, ["--headless=new", "--use-mock-keychain", "--password-store=basic", "--disable-gpu", "--no-first-run", "--no-sandbox", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: "ignore" });
const stop = setTimeout(() => { console.log("too slow"); proc.kill(); process.exit(1); }, 120000);
try {
  while (!existsSync(join(profile, "DevToolsActivePort"))) await sleep(100);
  const debug = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
  let target;
  while (!target) { try { target = (await (await fetch(`http://127.0.0.1:${debug}/json/list`)).json()).find((t) => t.type === "page"); } catch { await sleep(100); } }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r, { once: true }));
  let id = 0;
  const waiting = new Map();
  // Each of the page's service workers' state, as the browser tells it.
  const workers = new Map();
  ws.addEventListener("message", (e) => { const m = JSON.parse(e.data); if (m.method === "ServiceWorker.workerVersionUpdated") for (const v of m.params.versions) if (v.scriptURL.startsWith(`http://127.0.0.1:${port}/`)) workers.set(v.versionId, v.status); if (waiting.has(m.id)) { waiting.get(m.id)(m.result); waiting.delete(m.id); } });
  const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const run = async (expression) => { const r = await send("Runtime.evaluate", { expression, awaitPromise: true }); return r?.result?.value; };
  const open = async (path) => { await send("Page.navigate", { url: "about:blank" }); await send("Page.navigate", { url: `http://127.0.0.1:${port}${path}` }); };
  const until = async (what, test) => { for (let i = 0; i < 150; i++) { if (await run(test).catch(() => false)) return; await sleep(100); } console.log("never: " + what + "; the page: " + (await run("document.body.innerText"))); };
  const shows = async (step, text) => {
    await until(text, `document.getElementById("app").innerText.includes(${JSON.stringify(text)})`);
    // The picture has loaded too.
    await until("the picture", "[...document.images].length > 0 && [...document.images].every((i) => i.complete && i.naturalWidth > 0)");
    console.log(step + ": " + (await run("document.getElementById(\"app\").innerText")).trim());
  };
  const ready = (n) => until(n + " kept", `navigator.serviceWorker.getRegistration().then(async (r) => !!r && !!r.active && r.active.state === "activated" && !r.installing && !r.waiting && (await caches.keys()).length === ${n})`);
  await send("ServiceWorker.enable");
  await open("/");
  await shows("first visit", "Version one at /");
  await ready(1);
  await offline();
  await open("/");
  await shows("offline", "Version one at /");
  await open("/house/3");
  await shows("offline, a screen", "Version one at /house/3");
  console.log("offline, the API: " + (await run("fetch('/api').then((r) => r.text(), () => 'no network')")));
  site = builds[1];
  await online();
  await open("/");
  await shows("a new version", "Version two at /");
  console.log("the API: " + (await run("fetch('/api').then((r) => r.text(), () => 'no network')")));
  // The new version is kept beside the old one until no page runs that.
  await until("the new one waits", "navigator.serviceWorker.getRegistration().then((r) => !!r.waiting)");
  console.log("kept versions: " + (await run("caches.keys().then((k) => k.length)")));
  await send("Page.navigate", { url: "about:blank" });
  // With no page on the old version, the new one takes over (in its own time on a busy machine).
  const here = () => [...workers.values()].filter((s) => s !== "redundant");
  for (let i = 0; i < 300 && !(here().length === 1 && here()[0] === "activated"); i++) await sleep(100);
  if (here().join() !== "activated") console.log("never took over: " + JSON.stringify([...workers]));
  slow = true;
  const asked = Date.now();
  await open("/");
  await shows("a slow network", "Version two at /");
  console.log("within its time: " + (Date.now() - asked < 7000));
  slow = false;
  await ready(1);
  await offline();
  await open("/");
  await shows("offline again", "Version two at /");
  site = builds[2];
  await online();
  await open("/");
  await shows("given up", "Version two at /");
  await run("navigator.serviceWorker.getRegistration().then((r) => r && r.update())");
  await until("gone", "Promise.all([navigator.serviceWorker.getRegistration(), caches.keys()]).then(([r, k]) => !r && k.length === 0)");
  console.log("left: " + (await run("caches.keys().then((k) => k.length)")));
} finally {
  clearTimeout(stop);
  proc.kill();
}
process.exit(0);
