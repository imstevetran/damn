// node drive.mjs CHROME URL PROFILE_DIR
// Opens URL in headless Chrome and waits (real time, up to 30 s) until the
// page's title is PASS or FAIL; prints the title. Uses the DevTools
// protocol over a WebSocket, so a page that compiles wasm in the background
// is waited for (a --virtual-time-budget can run out first).
import { spawn } from "node:child_process";
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

const [chrome, url, profile] = process.argv.slice(2);
// (A new profile would ask the Mac for a keychain, in a dialog on the user's screen.)
const proc = spawn(chrome, [
  "--headless=new", "--use-mock-keychain", "--password-store=basic", "--disable-gpu", "--no-first-run", "--no-sandbox", "--remote-debugging-port=0", "--disable-popup-blocking",
  `--user-data-dir=${profile}`, "about:blank",
], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let deadline = Date.now() + 30000;
let result = "(no page)";
try {
  // Chrome can be slow to start while the rest of the suite runs: it has
  // its own time, and the page its 30 seconds after.
  const portFile = join(profile, "DevToolsActivePort");
  const started = Date.now() + 90000;
  while (!existsSync(portFile) && Date.now() < started) await sleep(100);
  deadline = Date.now() + 30000;
  const port = readFileSync(portFile, "utf8").split("\n")[0];
  let target;
  while (!target && Date.now() < deadline) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === "page");
    } catch { await sleep(100); }
  }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r, no) => { ws.addEventListener("open", r, { once: true }); setTimeout(() => no(new Error("Chrome's DevTools didn't open")), Math.max(0, deadline - Date.now())); });
  let id = 0;
  const waiting = new Map();
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(e.data);
    if (waiting.has(m.id)) { waiting.get(m.id)(m.result); waiting.delete(m.id); }
  });
  // Each message waits only until the deadline: a Chrome that stops
  // answering ends the run with a verdict, instead of holding it forever.
  const send = (method, params = {}) => new Promise((r, no) => {
    waiting.set(++id, r);
    ws.send(JSON.stringify({ id, method, params }));
    setTimeout(() => no(new Error("Chrome didn't answer " + method)), Math.max(0, deadline - Date.now()) + 1000);
  });
  // DRIVE_AUTHENTICATOR=1: a virtual passkey authenticator (a platform
  // one that sees the user), so a page can make and use passkeys.
  if (process.env.DRIVE_AUTHENTICATOR) {
    await send("WebAuthn.enable", {});
    await send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } });
  }
  await send("Page.navigate", { url });
  // DRIVE_SCRIPT=file: a test run in the page once it has loaded (a page
  // served by the program itself, with no harness beside it); it sets the
  // title to PASS or FAIL: what went wrong.
  if (process.env.DRIVE_SCRIPT) {
    const script = readFileSync(process.env.DRIVE_SCRIPT, "utf8");
    while (Date.now() < deadline) {
      const r = await send("Runtime.evaluate", { expression: "document.readyState" });
      if (r && r.result && r.result.value === "complete") break;
      await sleep(100);
    }
    await send("Runtime.evaluate", { expression: `(async () => { try { ${script}\n document.title = "PASS"; } catch (e) { document.title = "FAIL: " + e.message; } })()` });
  }
  while (Date.now() < deadline) {
    const r = await send("Runtime.evaluate", { expression: "document.readyState === 'complete' ? document.title : 'running'" });
    const title = r && r.result && r.result.value;
    // An app may set its own title (a game does): wait for the verdict.
    if (title && (title === "PASS" || title.startsWith("FAIL"))) { result = title; break; }
    await sleep(100);
  }
  ws.close();
} catch (e) {
  result = "driver error: " + e.message;
} finally {
  proc.kill("SIGKILL");
}
console.log(result);
process.exit(0);
