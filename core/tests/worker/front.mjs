// Calls the built Worker with a stand-in for the site behind it, and prints each answer.
import worker from "./front-out/worker.js";
const site = async (request, init) => {
  const r = request instanceof Request ? request : new Request(request, init);
  const at = new URL(r.url).pathname;
  const html = { "content-type": "text/html; charset=utf-8", vary: "Accept-Encoding", "cache-control": "max-age=600", etag: "\"1\"" };
  if (at === "/") return new Response("<html><body><nav>menu</nav><main><h1>Hello</h1><p>To <a href='b/'>B</a>.</p></main></body></html>", { headers: html });
  if (at === "/logo.png") return new Response(new Uint8Array([137, 0, 255]), { headers: { "content-type": "image/png" } });
  // A site that packs its reply whatever it's asked for (fetch unpacks the body).
  if (at === "/install.sh") return new Response("echo " + r.headers.get("accept-encoding"), { headers: { "content-type": "application/x-sh", "content-encoding": "gzip" } });
  if (at === "/old/") return new Response(null, { status: 301, headers: { location: "/new/" } });
  if (at === "/send") return new Response(r.method + " " + (await r.text()));
  return new Response("<h1>no such page</h1>", { status: 404, headers: html });
};
const ask = async (env, method, path, accept, body) => {
  const r = await worker.fetch(new Request("https://site.test" + path, { method, body, redirect: "manual", headers: accept ? { accept } : {} }), env, {});
  const bytes = new Uint8Array(await r.arrayBuffer());
  const said = r.headers.get("content-type") === "image/png" ? [...bytes].join(",") : JSON.stringify(new TextDecoder().decode(bytes));
  console.log([method, path, accept || "-", "->", r.status, r.headers.get("content-type"), "vary=" + r.headers.get("vary"), "cache=" + r.headers.get("cache-control"), "etag=" + r.headers.get("etag"), "to=" + r.headers.get("location"), said].join(" "));
};
const md = "text/markdown";
globalThis.fetch = site;
await ask({}, "GET", "/", "text/html");
await ask({}, "GET", "/", md);
await ask({}, "HEAD", "/", md);
await ask({}, "GET", "/nope", md);
await ask({}, "GET", "/nope", "text/html");
await ask({}, "GET", "/old/", md);
await ask({}, "GET", "/logo.png", md);
await ask({}, "POST", "/send", md, "a body");
// Packed only for who can unpack it: the visitor's own list is in cf on Cloudflare.
for (const [header, cf] of [["", undefined], ["gzip, br", undefined], ["gzip, br", ""], ["gzip, br", "gzip"]]) {
  const request = new Request("https://site.test/install.sh", { headers: header ? { "accept-encoding": header } : {} });
  if (cf !== undefined) Object.defineProperty(request, "cf", { value: { clientAcceptEncoding: cf } });
  const r = await worker.fetch(request, {}, {});
  console.log("packed for " + JSON.stringify([header, cf ?? null]) + ": " + r.headers.get("content-encoding") + ", " + (await r.text()));
}
const page = await worker.fetch(new Request("https://site.test/", { headers: { "accept-encoding": "gzip, br" } }), {}, {});
console.log("a page that came unpacked: " + page.headers.get("content-encoding"));
// The same, with the site's files deployed with the Worker.
globalThis.fetch = () => { throw new Error("no site to ask"); };
const own = { OWN_FILES: "yes", ASSETS: { fetch: site } };
await ask(own, "GET", "/", md);
await ask(own, "GET", "/", "text/html");
