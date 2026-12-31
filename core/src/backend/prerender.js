// The web build's first draw: runs a page's app.js once, on Node, against a
// small stand-in for the browser's document, and prints that draw as HTML
// (with the CSS it put in the page's head) for index.html to show while the
// code loads. The app then replaces it with its own draw, the same one, so
// a splash doesn't move. It also says what that draw read that differs from
// one visitor to the next (the window's size, saved storage, the address),
// so the build can leave out a draw that might not match.
//
// Usage: node - app.js < prerender.js   (prints one line of JSON)
"use strict";
const vm = require("vm");
const fs = require("fs");
const path = require("path");

const reads = { screen: false, storage: false, address: false, clock: false };

// Today's date and the time zone differ between the build and each visit:
// a draw that reads them is the visitor's own.
const RealDate = Date;
class PageDate extends RealDate {
  constructor(...args) {
    if (args.length === 0) reads.clock = true;
    super(...args);
  }
  static now() { reads.clock = true; return RealDate.now(); }
  getTimezoneOffset() { reads.clock = true; return super.getTimezoneOffset(); }
}
const PageIntl = Object.assign(Object.create(Intl), {
  DateTimeFormat: function (...args) { reads.clock = true; return new Intl.DateTimeFormat(...args); },
});
let drawn = null;
let app = null;
const heads = [];

const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
const esc = (t) => String(t).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const attr = (t) => String(t).replace(/&/g, "&amp;").replace(/"/g, "&quot;");
const kebab = (k) => (k.startsWith("--") ? k : k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()));

function style() {
  const props = new Map();
  const api = {
    setProperty: (k, v) => { if (v === "" || v == null) props.delete(k); else props.set(k, String(v)); },
    removeProperty: (k) => { props.delete(k); },
    getPropertyValue: (k) => props.get(k) || "",
  };
  return new Proxy(api, {
    get(t, k) {
      if (k in t) return t[k];
      if (k === "cssText") return [...props].map(([a, b]) => a + ": " + b).join("; ");
      if (typeof k !== "string") return undefined;
      return props.get(kebab(k)) || "";
    },
    set(t, k, v) {
      if (k === "cssText") { props.clear(); String(v).split(";").forEach((d) => { const i = d.indexOf(":"); if (i > 0) props.set(d.slice(0, i).trim(), d.slice(i + 1).trim()); }); return true; }
      const name = kebab(String(k));
      if (v === "" || v == null) props.delete(name); else props.set(name, String(v));
      return true;
    },
  });
}

class Text {
  constructor(t) { this.data = String(t); this.parentNode = null; this.nodeType = 3; }
  get textContent() { return this.data; }
  set textContent(t) { this.data = String(t); }
  html() { return esc(this.data); }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
}

// Properties that are attributes in the HTML.
const AS_ATTR = ["id", "value", "placeholder", "src", "alt", "href", "target", "rel", "type", "title", "name", "min", "max", "step", "role", "tabIndex"];
const AS_FLAG = ["checked", "disabled", "hidden", "readOnly", "multiple", "selected"];

class El {
  constructor(tag, ns) {
    this.tagName = tag.toUpperCase();
    this.localName = tag;
    this.namespaceURI = ns || null;
    this.nodeType = 1;
    this.childNodes = [];
    this.parentNode = null;
    this.attrs = new Map();
    this.style = style();
    this.dataset = {};
    this.props = {};
    const self = this;
    this.classList = {
      add: (...c) => { const s = self.classes(); c.forEach((x) => s.add(x)); self.className = [...s].join(" "); },
      remove: (...c) => { const s = self.classes(); c.forEach((x) => s.delete(x)); self.className = [...s].join(" "); },
      toggle: (c, on) => { const s = self.classes(); const want = on === undefined ? !s.has(c) : !!on; if (want) s.add(c); else s.delete(c); self.className = [...s].join(" "); return want; },
      contains: (c) => self.classes().has(c),
    };
    for (const k of [...AS_ATTR, ...AS_FLAG]) {
      Object.defineProperty(this, k, {
        get: () => (AS_FLAG.includes(k) ? !!this.props[k] : this.props[k] ?? ""),
        set: (v) => { this.props[k] = v; },
      });
    }
  }
  classes() { return new Set(String(this.getAttribute("class") || "").split(/\s+/).filter(Boolean)); }
  get className() { return this.getAttribute("class") || ""; }
  set className(v) { this.setAttribute("class", v); }
  get children() { return this.childNodes.filter((c) => c.nodeType === 1); }
  get firstChild() { return this.childNodes[0] || null; }
  get lastChild() { return this.childNodes[this.childNodes.length - 1] || null; }
  get firstElementChild() { return this.children[0] || null; }
  get nextSibling() { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] || null : null; }
  get previousSibling() { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) - 1] || null : null; }
  get isConnected() { let n = this; while (n.parentNode) n = n.parentNode; return n === documentElement; }
  get textContent() { return this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t) { this.childNodes.forEach((c) => (c.parentNode = null)); this.childNodes = t === "" || t == null ? [] : [adopt(new Text(t), this)]; }
  get innerText() { return this.textContent; }
  set innerText(t) { this.textContent = t; }
  set innerHTML(t) { if (t === "") this.textContent = ""; else throw new Error("innerHTML isn't drawn ahead"); }
  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  hasAttribute(k) { return this.attrs.has(k); }
  removeAttribute(k) { this.attrs.delete(k); }
  appendChild(c) { return this.insertBefore(c, null); }
  append(...cs) { cs.forEach((c) => this.appendChild(typeof c === "string" ? new Text(c) : c)); }
  insertBefore(c, before) {
    if (c.parentNode) c.parentNode.removeChild(c);
    const i = before ? this.childNodes.indexOf(before) : -1;
    if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c);
    c.parentNode = this;
    if (this === app && drawn === null) drawn = { ...reads };
    return c;
  }
  removeChild(c) { const i = this.childNodes.indexOf(c); if (i >= 0) this.childNodes.splice(i, 1); c.parentNode = null; return c; }
  replaceChild(n, old) { this.insertBefore(n, old); return this.removeChild(old); }
  replaceChildren(...cs) { this.textContent = ""; cs.forEach((c) => this.appendChild(c)); }
  replaceWith(n) { if (this.parentNode) this.parentNode.replaceChild(n, this); }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  contains(n) { while (n) { if (n === this) return true; n = n.parentNode; } return false; }
  addEventListener() {}
  removeEventListener() {}
  focus() {}
  blur() {}
  click() {}
  scrollTo() {}
  scrollIntoView() {}
  animate() { return { finished: Promise.resolve(), cancel() {}, onfinish: null }; }
  getBoundingClientRect() { return { x: 0, y: 0, left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  getBBox() { return { x: 0, y: 0, width: 0, height: 0 }; }
  getContext() { return new Proxy({}, { get: (t, k) => (k === "canvas" ? this : () => ({})), set: () => true }); }
  querySelector() { return null; }
  querySelectorAll() { return []; }
  closest() { return null; }
  html() {
    const tag = this.localName;
    let out = "<" + tag;
    const at = new Map(this.attrs);
    for (const k of AS_ATTR) if (this.props[k] !== undefined && this.props[k] !== "" && !at.has(k.toLowerCase())) at.set(k === "tabIndex" ? "tabindex" : k, this.props[k]);
    for (const k of AS_FLAG) if (this.props[k]) at.set(k.toLowerCase(), "");
    const css = this.style.cssText;
    if (css) at.set("style", css);
    for (const [k, v] of Object.entries(this.dataset)) at.set("data-" + kebab(k), v);
    for (const [k, v] of at) out += v === "" && AS_FLAG.map((f) => f.toLowerCase()).includes(k) ? " " + k : " " + k + "=\"" + attr(v) + "\"";
    out += ">";
    if (VOID.has(tag)) return out;
    if (tag === "textarea") return out + esc(this.props.value || "") + "</textarea>";
    return out + this.childNodes.map((c) => c.html()).join("") + "</" + tag + ">";
  }
}
const adopt = (c, p) => { c.parentNode = p; return c; };

const documentElement = new El("html");
const head = new El("head");
const body = new El("body");
documentElement.appendChild(head);
documentElement.appendChild(body);
app = new El("div");
app.id = "app";
body.appendChild(app);
const W = 1280, H = 800;
Object.defineProperty(documentElement, "clientWidth", { get: () => { reads.screen = true; return W; } });
Object.defineProperty(documentElement, "clientHeight", { get: () => { reads.screen = true; return H; } });

let title = "";
const byId = (n, id) => (n.nodeType === 1 && n.id === id ? n : n.childNodes ? n.childNodes.map((c) => byId(c, id)).find(Boolean) || null : null);
const document = {
  documentElement, head, body,
  get title() { return title; },
  set title(t) { title = String(t); },
  createElement: (t) => new El(t),
  createElementNS: (ns, t) => new El(t, ns),
  createTextNode: (t) => new Text(t),
  createDocumentFragment: () => new El("template"),
  getElementById: (id) => byId(documentElement, id),
  querySelector: () => null,
  querySelectorAll: () => [],
  addEventListener() {},
  removeEventListener() {},
  fonts: { add() {}, ready: Promise.resolve(), load: () => Promise.resolve([]) },
  activeElement: null,
  visibilityState: "visible",
  hidden: false,
};
const storage = {
  getItem: () => { reads.storage = true; return null; },
  setItem() {}, removeItem() {}, clear() {}, key: () => null, length: 0,
};
// The address: "/" for the first draw; nav.go while the app settles (a
// splash moving on) changes it, through history.
let addressPath = "/", addressHash = "";
const moveTo = (url) => {
  if (url == null || url === "") return;
  try {
    const u = new URL(String(url), "http://localhost" + addressPath);
    addressPath = u.pathname || "/";
    addressHash = u.hash || "";
  } catch {}
};
const location = {
  get hash() { reads.address = true; return addressHash; },
  set hash(v) { addressHash = v ? "#" + String(v).replace(/^#/, "") : ""; },
  // Only the hash is a screen's address (nav); the rest is the same for
  // every visitor of a page.
  // (With ui.browser.paths the path is the address too.)
  get pathname() { reads.address = true; return addressPath; },
  search: "", href: "http://localhost/",
  origin: "http://localhost", protocol: "http:", host: "localhost", hostname: "localhost",
  reload() {}, assign() {}, replace() {},
};
const history = { state: null, length: 1, pushState(s, t, url) { moveTo(url); }, replaceState(s, t, url) { moveTo(url); }, back() {}, forward() {}, go() {} };

// ELYSIUM_PRERENDER_DEBUG=1: what goes wrong while the app runs here, on
// stderr (the build goes on without the draw it couldn't take).
const debug = !!process.env.ELYSIUM_PRERENDER_DEBUG;
const failed = (where, e) => { if (debug) process.stderr.write("prerender: " + where + ": " + (e && e.stack ? e.stack : e) + "\n"); };

// What the app asks to run later: kept, and run after the first draw is
// taken, so the screen it settles on (after a splash) can be read too.
const timers = [];
let soon = [];
let timerSeq = 0, clock = 0;
const later = (f, ms, args) => {
  if (typeof f !== "function") return 0;
  const id = ++timerSeq;
  timers.push({ id, at: clock + Math.max(0, Number(ms) || 0), f, args });
  return id;
};
const forget = (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1); soon = soon.filter((x) => x.id !== id); };
const next = (f, id = ++timerSeq) => { if (typeof f === "function") soon.push({ id, f }); return id; };
const media = (q) => { reads.screen = true; return { matches: false, media: q, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} }; };
const noop = () => {};
const win = {
  document, location, history, localStorage: storage, sessionStorage: storage,
  // The page's language (ELY_PRERENDER_LANG: a site in several languages
  // draws each page in its own).
  navigator: { userAgent: "elysium-prerender", language: process.env.ELY_PRERENDER_LANG || "en", languages: [process.env.ELY_PRERENDER_LANG || "en"], onLine: true },
  get innerWidth() { reads.screen = true; return W; },
  get innerHeight() { reads.screen = true; return H; },
  get devicePixelRatio() { reads.screen = true; return 1; },
  screen: { get width() { reads.screen = true; return W; }, get height() { reads.screen = true; return H; } },
  matchMedia: media,
  addEventListener: noop, removeEventListener: noop, dispatchEvent: noop,
  // The first draw is taken before any timer or frame; they run after it
  // (intervals don't, as they never end).
  setTimeout: (f, ms, ...args) => later(f, ms, args), clearTimeout: forget, setInterval: () => 0, clearInterval: noop,
  requestAnimationFrame: (f) => next(() => f(clock)), cancelAnimationFrame: forget,
  requestIdleCallback: (f) => next(() => f({ didTimeout: false, timeRemaining: () => 50 })), cancelIdleCallback: forget,
  queueMicrotask: (f) => { next(f, 0); },
  scrollTo: noop, open: noop, alert: noop,
  // The time, as the timers run ahead: from 0, in milliseconds.
  performance: { now: () => clock, mark: noop, measure: noop, timeOrigin: 0 },
  getComputedStyle: () => style(),
  ResizeObserver: class { observe() {} unobserve() {} disconnect() {} },
  IntersectionObserver: class { observe() {} unobserve() {} disconnect() {} },
  MutationObserver: class { observe() {} disconnect() {} },
  FontFace: class { constructor(f) { this.family = f; } load() { return Promise.resolve(this); } },
  Image: class extends El { constructor() { super("img"); } },
  console: { log: noop, info: noop, warn: noop, error: noop, debug: noop },
  URL, URLSearchParams, TextEncoder, TextDecoder, Promise, Math, JSON, Date: PageDate, Map, Set, WeakMap, Symbol, Proxy, Reflect, Error,
  Uint8Array, Float32Array, Float64Array, Int32Array, ArrayBuffer, DataView, BigInt, Intl: PageIntl, structuredClone,
  btoa: (s) => Buffer.from(String(s), "binary").toString("base64"),
  atob: (s) => Buffer.from(String(s), "base64").toString("binary"),
};
win.window = win;
win.self = win;
win.globalThis = win;

// Runs what the app asked for, in time order, as if up to 10 seconds went
// by (for at most 3 real ones): a splash's timer, then the screen after it.
async function settle() {
  const end = Date.now() + 3000;
  // Each round: what's waiting for the next frame (a frame that asks for
  // another, as an animation does, waits for the next round), then the
  // next timer. Only frames left, a few rounds on: it has settled.
  let idle = 0;
  for (let round = 0; round < 500 && Date.now() < end; round++) {
    await new Promise((r) => setImmediate(r));
    const batch = soon.splice(0);
    for (const x of batch) { try { x.f(); } catch (e) { failed("a frame or task", e); } }
    await new Promise((r) => setImmediate(r));
    timers.sort((a, b) => a.at - b.at || a.id - b.id);
    if (timers.length && timers[0].at <= 10000) {
      const t = timers.shift();
      clock = t.at;
      try { t.f(...(t.args || [])); } catch (e) { failed("a timer", e); }
      idle = 0;
    } else if (!soon.length || ++idle > 5) {
      break;
    }
  }
}

const file = process.argv[2];
const code = fs.readFileSync(file, "utf8").replace(/^\s*(import|export)\b.*$/gm, "");
(async () => {
  let out;
  try {
    // The page's language in its own file, which the page loads before app.js.
    const text = path.join(path.dirname(file), `text-${process.env.ELY_PRERENDER_LANG || ""}.js`);
    if (fs.existsSync(text)) win.__elyText = vm.runInNewContext(`${fs.readFileSync(text, "utf8")}\n__elyText`, {});
    vm.runInNewContext(code, win, { filename: file, timeout: 5000 });
    for (const s of head.childNodes) if (s.localName === "style") heads.push({ id: s.id || "", css: s.textContent });
    if (drawn === null) throw new Error("the app drew nothing into #app");
    out = { ok: true, html: app.childNodes.map((c) => c.html()).join(""), cls: app.className, head: heads, title, reads: drawn };
    // The screen it settles on, when that's another (for crawlers, so
    // without the canvases they can't read).
    try {
      await settle();
      const settled = app.childNodes.map((c) => c.html()).join("").replace(/<canvas\b[^>]*>(<\/canvas>)?/g, "");
      if (settled !== out.html && settled.trim() !== "") out.settled = settled;
      else if (debug) process.stderr.write("prerender: the app settled on its first draw\n");
    } catch (e) { failed("settling", e); }
  } catch (e) {
    failed("the first draw", e);
    out = { ok: false, error: String(e && e.message ? e.message : e) };
  }
  // Exit once it's all written: a pipe takes 64 KB at a time, and exiting
  // right after write() would cut a big first draw short.
  process.stdout.write(JSON.stringify(out) + "\n", () => process.exit(0));
})();
