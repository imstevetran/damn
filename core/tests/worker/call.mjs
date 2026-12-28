// Calls a built Worker's fetch as Cloudflare would, and prints each answer.
import worker from "./out/worker.js";
const env = { API_KEY: "k123", FAR: process.argv[2] };
const ask = async (method, path, body) => {
  const r = await worker.fetch(new Request("http://w.test" + path, { method, body }), env, {});
  const text = await r.text();
  console.log(method + " " + path + " -> " + r.status + " " + (r.headers.get("content-type") || "") + " " + (text.length > 80 ? text.slice(0, 15) + "..." : text));
};
await ask("GET", "/users/7");
await ask("POST", "/echo?q=salt%20%26%20pepper", "hi there");
await ask("GET", "/nope");
await ask("GET", "/far");
await ask("GET", "/broken");
await ask("GET", "/");
