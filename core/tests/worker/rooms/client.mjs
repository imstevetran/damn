// node client.mjs http://127.0.0.1:PORT: talk to rooms.dn, print what it says.
const at = process.argv[2];
const get = async (p) => { const r = await fetch(at + p); return r.status + " " + await r.text(); };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
for (const p of ["/say?text=one", "/say?text=two", "/all", "/set", "/read?key=theme", "/refuse", "/ws"]) console.log(p, await get(p));
const open = (name) => new Promise((ok, no) => {
  const ws = new WebSocket(at.replace("http", "ws") + "/ws?name=" + name);
  ws.heard = [];
  ws.onmessage = (e) => { ws.heard.push(e.data); if (ws.heard.length === 1) ok(ws); };
  ws.onerror = () => no(new Error("the socket didn't open"));
});
const ann = await open("Ann"), bo = await open("Bo");
ann.send("hi");
await wait(400);
console.log(await get("/remind"));
await wait(900);
bo.close();
await wait(400);
console.log("ann", JSON.stringify(ann.heard));
console.log("bo", JSON.stringify(bo.heard));
console.log("rang", await get("/read?key=rang"), "left", await get("/read?key=left"));
ann.close();
