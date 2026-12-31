// Calls the built Worker with a stand-in for the site behind it, and prints each answer.
import worker from "./front-out/worker.js";
const site = async (request, init) => {
  const r = request instanceof Request ? request : new Request(request, init);
  const at = new URL(r.url).pathname;
  const html = { "content-type": "text/html; charset=utf-8", vary: "Accept-Encoding", etag: "\"1\"" };
  if (at === "/") return new Response("<html><body><nav>menu</nav><main><h1>Hello</h1><p>To <a href='b/'>B</a>.</p></main></body></html>", { headers: html });
  if (at === "/logo.png") return new Response(new Uint8Array([137, 0, 255]), { headers: { "content-type": "image/png" } });
  if (at === "/old/") return new Response(null, { status: 301, headers: { location: "/new/" } });
  if (at === "/send") return new Response(r.method + " " + (await r.text()));
  return new Response("<h1>no such page</h1>", { status: 404, headers: html });
};
const ask = async (env, method, path, accept, body) => {
  const r = await worker.fetch(new Request("https://site.test" + path, { method, body, redirect: "manual", headers: accept ? { accept } : {} }), env, {});
  const bytes = new Uint8Array(await r.arrayBuffer());
  const said = r.headers.get("content-type") === "image/png" ? [...bytes].join(",") : JSON.stringify(new TextDecoder().decode(bytes));
  console.log([method, path, accept || "-", "->", r.status, r.headers.get("content-type"), "vary=" + r.headers.get("vary"), "etag=" + r.headers.get("etag"), "to=" + r.headers.get("location"), said].join(" "));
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
// The same, with the site's files deployed with the Worker.
globalThis.fetch = () => { throw new Error("no site to ask"); };
const own = { OWN_FILES: "yes", ASSETS: { fetch: site } };
await ask(own, "GET", "/", md);
await ask(own, "GET", "/", "text/html");
