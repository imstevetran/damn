// rooms.dn as a Worker, with a stand-in for what Cloudflare gives a Durable
// Object: storage in a real SQLite, sockets, an alarm.
import { DatabaseSync } from "node:sqlite";
import { registerHooks } from "node:module";
registerHooks({
  resolve: (name, at, next) => (name === "cloudflare:workers" ? { url: "data:text/javascript,export class DurableObject { constructor(ctx, env) { this.ctx = ctx; this.env = env; } }", shortCircuit: true } : next(name, at)),
});
const { default: worker, ...classes } = await import("./rooms-out/worker.js");
const { ChatRoom } = classes;

function context() {
  const db = new DatabaseSync(":memory:"), values = new Map(), sockets = [];
  const ctx = {
    rings: null,
    ready: null,
    blockConcurrencyWhile: (f) => (ctx.ready = f()),
    waitUntil: () => {},
    acceptWebSocket: (ws) => sockets.push(ws),
    getWebSockets: () => sockets,
    storage: {
      sql: { exec: (text, ...p) => { const rows = db.prepare(text).all(...p); return { toArray: () => rows, one: () => rows[0] }; } },
      transactionSync: (f) => { db.exec("SAVEPOINT s"); try { const r = f(); db.exec("RELEASE s"); return r; } catch (e) { db.exec("ROLLBACK TO s; RELEASE s"); throw e; } },
      kv: {
        get: (k) => structuredClone(values.get(k)),
        put: (k, v) => values.set(k, structuredClone(v)),
        delete: (k) => values.delete(k),
        list: ({ prefix }) => [...values].filter(([k]) => k.startsWith(prefix)).sort(),
      },
      setAlarm: async (at) => { ctx.rings = at; },
      deleteAlarm: async () => { ctx.rings = null; },
    },
  };
  return ctx;
}
const objects = new Map(), contexts = new Map();
const env = {
  CHAT: {
    idFromName: (name) => name,
    get: (id) => {
      if (!contexts.has(id)) contexts.set(id, context());
      if (!objects.has(id)) objects.set(id, new ChatRoom(contexts.get(id), env));
      const o = objects.get(id);
      return { damnCall: async (...a) => { await contexts.get(id).ready; return structuredClone(await o.damnCall(...a)); }, fetch: (r) => o.fetch(r) };
    },
  },
};
const ctx = { waitUntil: () => {} };
const get = async (path) => { const r = await worker.fetch(new Request("http://w.test" + path), env, ctx); return r.status + " " + (await r.text()); };
for (const path of ["/say?text=one", "/all", "/set", "/read?key=theme", "/refuse", "/ws", "/remind"]) console.log(path, await get(path));
const lobby = contexts.get("lobby");
console.log("an alarm within 300 ms:", lobby.rings > Date.now() && lobby.rings <= Date.now() + 300);

// Two sockets, opened through the handler.
class Socket {
  heard = []; readyState = 1; note = null;
  send(text) { this.heard.push(text); }
  close() { this.readyState = 3; }
  serializeAttachment(v) { this.note = structuredClone(v); }
  deserializeAttachment() { return structuredClone(this.note); }
}
globalThis.WebSocketPair = class { constructor() { this[0] = {}; this[1] = new Socket(); } };
const Plain = globalThis.Response;
globalThis.Response = class extends Plain { constructor(body, init) { super(body, init && init.status === 101 ? { ...init, status: 200 } : init); } };
for (const name of ["Ann", "Bo"]) {
  const r = await worker.fetch(new Request("http://w.test/ws?name=" + name, { headers: { upgrade: "websocket", "sec-websocket-protocol": "chat, other" } }), env, ctx);
  console.log("subprotocol", r.headers.get("sec-websocket-protocol"));
}
// The object sleeps, and wakes for a message: its sockets and data are kept.
objects.set("lobby", new ChatRoom(lobby, env));
await lobby.ready;
const [ann, bo] = lobby.getWebSockets();
await objects.get("lobby").webSocketMessage(ann, "hi");
await objects.get("lobby").webSocketClose(bo, 1005);
await objects.get("lobby").alarm();
console.log("ann", ann.heard.join(" | "));
console.log("bo", bo.heard.join(" | "));
console.log(await get("/lines"), await get("/read?key=left"), await get("/read?key=rang"));
