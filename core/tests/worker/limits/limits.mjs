// Cloudflare's rate limiter and files, as their bindings answer.
import worker from "./limits-out/worker.js";
const asked = [];
const env = {
  LOGIN: { limit: async ({ key }) => { asked.push(key); return { success: asked.filter((k) => k === key).length <= 1 }; } },
  ASSETS: { fetch: async (request) => new Response("the file " + new URL(request.url).pathname) },
};
for (const path of ["/?who=ann", "/?who=ann", "/?who=bob", "/about"]) {
  const r = await worker.fetch(new Request("http://w.test" + path), env, { waitUntil() {} });
  console.log(path + " -> " + r.status + " " + (await r.text()));
}
