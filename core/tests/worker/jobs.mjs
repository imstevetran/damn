// Calls a Worker's fetch and scheduled as Cloudflare would: what's still
// running after a reply is what was given to ctx.waitUntil.
import worker from "./jobs-out/worker.js";
const env = { FAR: process.argv[2] };
const during = async (what, f) => {
  const waits = [];
  const got = await f({ waitUntil: (p) => waits.push(p) });
  console.log(what + " -> " + got + ", " + waits.length + " to wait for");
  await Promise.all(waits);
  console.log("all done");
};
const get = (path) => async (ctx) => (await worker.fetch(new Request("http://w.test" + path), env, ctx)).text();
await during("GET /quick", get("/quick"));
await during("GET /", get("/"));
await during("*/5", (ctx) => worker.scheduled({ cron: "*/5 * * * *" }, env, ctx));
await during("8:00", (ctx) => worker.scheduled({ cron: "0 8 * * *" }, env, ctx));
