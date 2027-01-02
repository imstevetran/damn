// ==== Damn UI runtime for the browser (Phase 9) ====
// Components draw into the real DOM. Each change re-renders from the root
// and patches what differs, keeping a component's state, and an input's
// focus and caret, across renders. Time travel works as in the Flutter
// runtime: every change is recorded with the state before and after it.
const __ui = (() => {
  class Component {
    constructor(props) { this.props = props; }
    $state() { return {}; }
    $restore(_) {}
  }

  const view = (name, a, values, children, on, key) => ({ t: "el", name, a, values, children, on, key });
  const comp = (cls, props, key) => ({ t: "comp", cls, props, key });

  // ---------- drawing ----------
  const named = {
    red: "#e53935", green: "#43a047", blue: "#1e88e5", black: "#000", white: "#fff", grey: "#9e9e9e",
    gray: "#9e9e9e", orange: "#fb8c00", yellow: "#fdd835", purple: "#8e24aa", pink: "#d81b60",
    teal: "#00897b", transparent: "transparent",
  };
  // `theme { primary: "#1F3A5F" }`: its roles, each a CSS variable, so a
  // colour can be given by role (`background="primary"`) and dark mode
  // follows the system.
  const roles = new Set();
  const roleVar = (name) => "--ely-" + name.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
  // A Button's variant the theme doesn't name still has its colour.
  const variantColours = { danger: "#b42318", success: "#15803d", warning: "#b45309" };
  // `"surface/50"`: a colour or role at 50% opacity.
  const color = (v) => {
    if (typeof v !== "string") return null;
    const slash = v.lastIndexOf("/");
    if (slash > 0) {
      const pct = parseFloat(v.slice(slash + 1));
      const base = color(v.slice(0, slash).trim());
      if (!Number.isNaN(pct) && base) return "color-mix(in srgb, " + base + " " + Math.min(Math.max(pct, 0), 100) + "%, transparent)";
    }
    return roles.has(v) ? "var(" + roleVar(v) + ")" : named[v.toLowerCase()] || v;
  };
  // font="heading" or "body": the theme's fonts; any other name is a family.
  const fontCss = (f) => {
    if (typeof f !== "string" || f === "") return "";
    if (f === "heading") return "var(--ely-heading-font, var(--ely-font, inherit))";
    if (f === "body") return "var(--ely-font, inherit)";
    return family(f) + ", var(--ely-font, system-ui, sans-serif)";
  };
  // A family's name in CSS: quoted, except the generic ones (serif, system-ui...).
  const generic = new Set(["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "math", "emoji"]);
  function family(f) {
    const s = String(f).trim();
    if (generic.has(s)) return s;
    // "assets/fonts/Geist.ttf": a font file the page carries, named by its file name.
    if (/\.(ttf|otf|woff2?)$/i.test(s)) {
      const name = s.split("/").pop().replace(/\.[^.]+$/, "");
      // (A family the page's first draw already declares is loading with the page.)
      const declared = typeof document !== "undefined" && document.fonts && typeof document.fonts[Symbol.iterator] === "function" && [...document.fonts].some((f) => f.family.replace(/^"|"$/g, "") === name);
      if (!fontFiles.has(s) && !declared && typeof FontFace === "function" && typeof document !== "undefined" && typeof fetch === "function") {
        // A variable font (one file for every weight) is loaded for the
        // whole range, so weight={650} draws at 650; a font of one weight
        // is made bolder by the browser.
        fetch(__ely.assetUrl(s))
          .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(r.status)))
          .then((bytes) => {
            const face = new FontFace(name, bytes, variable(new DataView(bytes)) ? { weight: "1 1000" } : {});
            document.fonts.add(face);
            return face.load();
          })
          .catch((e) => console.warn("the font " + s + " could not load: " + e));
      }
      fontFiles.add(s);
      return JSON.stringify(name);
    }
    return JSON.stringify(s);
  }
  const fontFiles = new Set();
  // Whether a font file has an `fvar` table (it's variable): TrueType and
  // OpenType, WOFF, and WOFF2's packed table list (fvar is its tag 47).
  function variable(d) {
    try {
      const sig = d.getUint32(0);
      if (sig === 0x774f4632) {
        const n = d.getUint16(12);
        let at = 48;
        const base128 = () => { let v = 0; for (let i = 0; i < 5; i++) { const b = d.getUint8(at++); v = v * 128 + (b & 127); if (!(b & 128)) break; } return v; };
        for (let i = 0; i < n; i++) {
          const flags = d.getUint8(at++);
          const tag = flags & 63;
          let name = tag;
          if (tag === 63) { name = d.getUint32(at); at += 4; }
          if (tag === 47 || name === 0x66766172) return true;
          base128();
          const version = (flags >> 6) & 3;
          // glyf and loca (tags 10, 11) carry a second length unless left
          // as they are (3); every other table only when transformed.
          const transformed = tag === 10 || tag === 11 ? version !== 3 : version !== 0;
          if (transformed) base128();
        }
        return false;
      }
      const woff = sig === 0x774f4646;
      const n = d.getUint16(woff ? 12 : 4);
      const size = woff ? 20 : 16;
      for (let i = 0, at = woff ? 44 : 12; i < n; i++, at += size) if (d.getUint32(at) === 0x66766172) return true;
    } catch (e) {}
    return false;
  }
  function theme(light, dark) {
    const block = (t) => {
      if (!t || typeof t !== "object") return "";
      let out = "";
      for (const [k, v] of Object.entries(t)) {
        if (k === "font") out += "--ely-font: " + family(v) + ", system-ui, -apple-system, \"Segoe UI\", sans-serif;";
        else if (k === "headingFont") out += "--ely-heading-font: " + family(v) + ", var(--ely-font, system-ui, -apple-system, \"Segoe UI\", sans-serif);";
        else if (k === "radius") out += "--ely-radius: " + (typeof v === "number" ? v + "px" : String(v)) + ";";
        else if (k === "focusWidth") out += "--ely-focus-width: " + (typeof v === "number" ? v + "px" : String(v)) + ";";
        else if (typeof v === "string") { roles.add(k); out += roleVar(k) + ": " + (named[v.toLowerCase()] || v) + ";"; }
      }
      return out;
    };
    let css = ":root {" + block(light) + "}";
    if (dark) css += "@media (prefers-color-scheme: dark) { :root {" + block(dark) + "} }";
    let el = document.getElementById("ely-theme");
    if (!el) { el = document.createElement("style"); el.id = "ely-theme"; document.head.appendChild(el); }
    el.textContent = css;
    // A <Game> in the page draws with the same roles.
    if (__ely.game && __ely.game.theme) __ely.game.theme(light, dark);
  }
  const px = (v) => (typeof v === "number" ? v + "px" : null);
  const text = (v) => (typeof v === "string" ? v : __ely.show(v));
  const first = (v) => (v.values.length ? v.values[0] : null);
  const CONTAINERS = new Set(["Column", "Row", "Grid", "Stack", "ScrollView", "ListView", "Card", "Screen", "Sheet", "Float"]);
  const WIDE = new Set(["TextField", "Checkbox", "Switch", "Slider", "Picker"]);
  const TAG = {
    Text: "p", Button: "button", TextField: "input", Checkbox: "label", Switch: "label", Slider: "input", Picker: "label",
    Image: "img", Video: "video", Spacer: "div", Column: "div", Row: "div", Grid: "div", Stack: "div", ScrollView: "div", ListView: "div",
    Card: "div", Screen: "div", Game: "canvas", Link: "a", Span: "span",
  };

  // A record of what is on screen: its vnode, DOM node, children, and the
  // component instance for a component.
  function create(v) {
    if (v.t === "comp") {
      // A component in its own file: an empty place until the file is in.
      if (v.cls.lazy && !v.cls.cls) {
        v.cls.load();
        const dom = document.createElement("div");
        dom.className = "ely-loading";
        return { v, inst: null, kid: null, dom };
      }
      const inst = new (v.cls.lazy ? v.cls.cls : v.cls)(v.props);
      const rec = { v, inst, kid: null, dom: null };
      rec.kid = create(inst.render());
      rec.dom = rec.kid.dom;
      return rec;
    }
    // A React component (an npm import): an element React draws into.
    if (v.name === "React") {
      const dom = document.createElement("div");
      dom.className = "ely-react";
      const rec = { v, dom, kids: [] };
      reactDraw(rec);
      return rec;
    }
    // heading={1..6}: an <h1>..<h6>, for screen readers and the page's outline.
    const level = headingOf(v);
    // A Button or Card that's a heading is the button, in a heading of its own.
    const held = level && v.name !== "Text";
    // A Form is a real <form> (a Column of fields): the browser sees it sent.
    const tag = level && !held ? "h" + level : v.name === "Column" && v.a && v.a.form === true ? "form" : v.name === "Text" && v.a && v.a.labels === true ? "label" : TAG[v.name] || "div";
    // An Svg is an <svg> holding one <path>.
    const dom = v.name === "Svg" ? document.createElementNS(SVG, "svg") : document.createElement(tag);
    if (v.name === "Svg") dom.appendChild(document.createElementNS(SVG, "path"));
    dom.setAttribute("class", "ely-" + v.name.toLowerCase());
    // A field's label: a click on it goes to the field beside it.
    if (tag === "label") dom.addEventListener("click", () => { const f = dom.parentElement && dom.parentElement.querySelector("input"); if (f) f.focus(); });
    // (The page doesn't check the fields itself: the form module does.)
    if (tag === "form") dom.noValidate = true;
    let rec = { v, dom, kids: [] };
    if (held) {
      const outer = document.createElement("h" + level);
      outer.className = "ely-heading-holds";
      outer.appendChild(dom);
      rec = { v, dom: outer, el: dom, kids: [] };
    }
    listen(rec);
    // onAppear: once, after the draw that first shows it.
    if (v.on && typeof v.on.onAppear === "function") queueMicrotask(() => rec.v.on.onAppear && rec.v.on.onAppear());
    watchLayout(rec);
    watchScroll(rec);
    watchFiles(rec);
    if (v.name === "Checkbox" || v.name === "Switch") {
      const box = document.createElement("input");
      box.type = "checkbox";
      if (v.name === "Switch") box.setAttribute("role", "switch");
      box.addEventListener("change", () => fire(rec, "onChange", box.checked));
      dom.append(box, document.createElement("span"));
    } else if (v.name === "Picker") {
      // A Picker: its label, then the browser's own select (keyboard, screen readers and phones' wheels come with it).
      const sel = document.createElement("select");
      sel.addEventListener("change", () => fire(rec, "onChange", sel.value));
      dom.append(document.createElement("span"), sel);
    } else if (v.name === "Screen") {
      const h = document.createElement("h1");
      const main = document.createElement("div");
      main.className = "ely-screen-body";
      dom.append(h, main);
    } else if (v.name === "Sheet") {
      sheet(rec);
    } else if (v.name === "Float") {
      // Its views live in a body that moves to the floating window and back.
      dom._body = document.createElement("div");
      dom._body.className = "ely-float-body";
      dom.style.display = "none";
      dom.append(dom._body);
    }
    update(rec, v);
    // How it comes in (transition="fade" | "slide" | "scale").
    const how = v.a.transition;
    if (how === "fade" || how === "slide" || how === "scale") dom.classList.add("ely-in-" + how);
    return rec;
  }

  // A view's cursor attribute as CSS: a name as it is, a picture (with its
  // hot spot after it, "hand.png 4 2") from the page's folder.
  function cursorCss(c) {
    if (c === undefined || c === null || c === "") return "";
    const [name, x, y] = String(c).trim().split(/\s+/);
    return name.includes(".") ? `url("${__ely.assetUrl(name)}") ${Number(x) || 0} ${Number(y) || 0}, auto` : name;
  }

  // border="1 #e4e4e7": its width, then its colour (a colour alone: 1 wide).
  function borderCss(b) {
    if (typeof b !== "string" || b.trim() === "") return "";
    const parts = b.trim().split(/\s+/);
    const w = Number(parts[0]);
    return Number.isFinite(w) ? `${w}px solid ${color(parts[1] || "#000")}` : `1px solid ${color(parts[0])}`;
  }
  // shadow={n}: how high it floats, 0 to 4; or shadow="0 8 24 #1c191722":
  // its offset across and down, its blur, then its colour.
  // lines={1}: on one line, never wrapped; lines={n}: at most n lines; the
  // rest ends in "…".
  function linesCss(s, n) {
    const k = typeof n === "number" && n >= 1 ? Math.floor(n) : 0;
    s.whiteSpace = k === 1 ? "nowrap" : "";
    s.textOverflow = k ? "ellipsis" : "";
    s.overflow = k ? "hidden" : s.overflow;
    s.display = k > 1 ? "-webkit-box" : "";
    s.webkitBoxOrient = k > 1 ? "vertical" : "";
    s.webkitLineClamp = k > 1 ? String(k) : "";
    s.minWidth = k ? "0" : s.minWidth;
  }
  function shadowCss(n) {
    // shadow={0} or "none": no shadow, a Card's default one too.
    if (n === 0 || n === "none") return "none";
    // Several, separated by commas (a contact shadow under a wide one); each
    // across, down, blur, spread, colour, and `inset` for one inside it.
    if (typeof n === "string") {
      return args(n).map(shadowParts).filter(Boolean).map((sh) => `${sh.inset ? "inset " : ""}${sh.x}px ${sh.y}px ${sh.blur}px ${sh.spread}px ${color(sh.color)}`).join(", ");
    }
    const k = Math.min(4, Math.max(0, Number(n) || 0));
    return k > 0 ? `0 ${k}px ${k * 3}px rgba(0, 0, 0, ${0.08 + k * 0.03})` : "";
  }
  function shadowParts(t) {
    let parts = t.trim().split(/\s+/);
    const inset = parts.includes("inset");
    parts = parts.filter((p) => p !== "inset");
    const nums = [];
    while (parts.length && Number.isFinite(Number(parts[0]))) nums.push(Number(parts.shift()));
    if (!nums.length) return null;
    const [x, y, blur, spread] = nums.length === 1 ? [0, 0, nums[0], 0] : nums.length === 2 ? [0, nums[0], nums[1], 0] : [nums[0], nums[1], nums[2], nums[3] || 0];
    return { x, y, blur, spread, inset, color: parts.join(" ") || "rgba(0, 0, 0, .2)" };
  }
  // A call's arguments, split at the commas outside brackets.
  function args(t) {
    const out = [];
    let depth = 0, cur = "";
    for (const ch of t) {
      if (ch === "(") depth++;
      if (ch === ")") depth--;
      if (ch === "," && depth === 0) { out.push(cur.trim()); cur = ""; } else cur += ch;
    }
    if (cur.trim()) out.push(cur.trim());
    return out;
  }
  // background: a colour or role; "gradient(180, #f6f1e7, #efe7d6)" (its
  // angle, 180 going down, then its colours); or "dots(#d6cfc0, 16, 1.5)",
  // a grid of dots (their colour, how far apart, how big; a colour under them last).
  function backgroundCss(v) {
    if (typeof v !== "string") return "";
    const m = /^(gradient|dots)\((.*)\)$/.exec(v.trim());
    if (!m) return color(v) || "";
    const xs = args(m[2]);
    if (m[1] === "gradient") {
      const angle = Number(xs[0]);
      const stops = (Number.isFinite(angle) ? xs.slice(1) : xs).map(color);
      return `linear-gradient(${Number.isFinite(angle) ? angle : 180}deg, ${stops.join(", ")})`;
    }
    const gap = Number(xs[1]) || 16, size = Number(xs[2]) || 1;
    const dots = `radial-gradient(circle, ${color(xs[0])} ${size}px, transparent ${size + 0.5}px) 0 0 / ${gap}px ${gap}px`;
    return xs[3] ? `${dots}, ${color(xs[3])}` : dots;
  }

  // onLayout: its size after layout ({width, height}), each time it changes.
  // A view that went away (replaced in a new render) reports no more: its
  // element, out of the page, would measure 0. A view kept by a new render
  // that has onLayout only now is watched from then.
  function watchLayout(rec) {
    const v = rec.v;
    if (rec._layout || !v.on || typeof v.on.onLayout !== "function" || typeof ResizeObserver !== "function") return;
    const el = rec.el || rec.dom;
    let last = "";
    const report = () => {
      if (!el.isConnected) { last = ""; return; }
      const r = el.getBoundingClientRect();
      const size = { width: Math.round(r.width * 2) / 2, height: Math.round(r.height * 2) / 2 };
      const k = size.width + "x" + size.height;
      if (k === last || !rec.v.on.onLayout) return;
      last = k;
      rec.v.on.onLayout(size);
    };
    rec._layout = new ResizeObserver(report);
    rec._layout.observe(el);
  }

  // onScroll: how far a ScrollView is scrolled, in points, once a frame while
  // it moves.
  function watchScroll(rec) {
    if (rec._scroll || !rec.v.on || typeof rec.v.on.onScroll !== "function") return;
    const el = rec.el || rec.dom;
    let last = 0, waiting = false;
    rec._scroll = true;
    el.addEventListener("scroll", () => {
      if (waiting) return;
      waiting = true;
      requestAnimationFrame(() => {
        waiting = false;
        const at = rec.v.a && rec.v.a.horizontal === true ? el.scrollLeft : el.scrollTop;
        if (at === last || !rec.v.on.onScroll) return;
        last = at;
        rec.v.on.onScroll(at);
      });
    }, { passive: true });
  }

  // onDrop: files dragged from the computer onto the view (it shows a ring
  // while they're over it). onPaste: files pasted (a copied picture) while
  // the view or something in it has the focus, or anywhere on the page when
  // no view with the focus takes them: the newest such view on screen.
  const pasters = new Set();
  let pasteWatched = false;
  function watchFiles(rec) {
    const v = rec.v, el = rec.el || rec.dom;
    if (!rec._drop && v.on && typeof v.on.onDrop === "function") {
      rec._drop = true;
      let depth = 0;
      const has = (e) => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes("Files");
      el.addEventListener("dragenter", (e) => { if (!has(e) || !rec.v.on.onDrop) return; e.preventDefault(); depth++; el.classList.add("ely-drop-over"); });
      el.addEventListener("dragover", (e) => { if (!has(e) || !rec.v.on.onDrop) return; e.preventDefault(); e.dataTransfer.dropEffect = "copy"; });
      el.addEventListener("dragleave", () => { depth = Math.max(0, depth - 1); if (depth === 0) el.classList.remove("ely-drop-over"); });
      el.addEventListener("drop", async (e) => {
        if (!has(e) || !rec.v.on.onDrop) return;
        e.preventDefault();
        e.stopPropagation();
        depth = 0;
        el.classList.remove("ely-drop-over");
        const got = await __ely.filesOfList(e.dataTransfer.files, rec.v.a.readFiles !== false);
        if (got.length && rec.v.on.onDrop) __ely.resumed(rec.v.on.onDrop(got));
      });
    }
    if (!rec._paste && v.on && typeof v.on.onPaste === "function") {
      rec._paste = true;
      pasters.add(rec);
      if (!pasteWatched) {
        pasteWatched = true;
        document.addEventListener("paste", async (e) => {
          const list = e.clipboardData ? Array.from(e.clipboardData.files || []) : [];
          if (!list.length) return;
          const live = [...pasters].filter((r) => (r.el || r.dom).isConnected && r.v.on && r.v.on.onPaste);
          for (const r of [...pasters]) if (!(r.el || r.dom).isConnected) pasters.delete(r);
          const focused = document.activeElement;
          const inside = live.filter((r) => focused && (r.el || r.dom).contains(focused));
          // The innermost view holding the focus, else the newest one.
          const to = inside.length ? inside[inside.length - 1] : live[live.length - 1];
          if (!to) return;
          e.preventDefault();
          const got = await __ely.filesOfList(list, to.v.a.readFiles !== false);
          if (got.length && to.v.on.onPaste) __ely.resumed(to.v.on.onPaste(got));
        });
      }
    }
  }

  function fire(rec, event, value) {
    const on = rec.v.on;
    if (on["$bind"]) on["$bind"](value);
    if (on[event]) on[event](value);
  }

  // DOM listeners are added once and call the newest handlers.
  function listen(rec) {
    const d = rec.el || rec.dom;
    // A Form (a <form>): sent once, by its submit event, whether by Enter in
    // a field or by its submit button.
    if (d.tagName === "FORM") d.addEventListener("submit", (e) => { e.preventDefault(); if (rec.v.on.onSubmit) rec.v.on.onSubmit(); });
    switch (rec.v.name) {
      case "Button":
      case "Card":
      case "Span":
        // (A form's submit button sends the form through its submit event.)
        d.addEventListener("click", (e) => {
          // A control in a card (a checkbox, a button, a field, a link) answers its own click, not the card.
          if (rec.v.name === "Card" && e.target !== d && e.target.closest("button, a, input, select, textarea, label, .ely-clickable") !== d) return;
          if (rec.v.on.onClick && !(d.type === "submit" && d.form)) rec.v.on.onClick();
        });
        // A card that answers a click is a button for the keyboard too.
        if (rec.v.name !== "Button") {
          d.addEventListener("keydown", (e) => {
            if ((e.key === "Enter" || e.key === " ") && rec.v.on.onClick && e.target === d) {
              e.preventDefault();
              rec.v.on.onClick();
            }
          });
        }
        break;
      // A link to a screen goes there here; a web address, or a click that
      // asks for a new tab, is the browser's.
      case "Link":
        d.addEventListener("click", (e) => {
          if (external(rec.v.a.to) || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
          e.preventDefault();
          if (rec.v.on.onClick) rec.v.on.onClick();
        });
        break;
      case "TextField":
        d.type = "text";
        d.addEventListener("input", () => fire(rec, "onChange", d.value));
        d.addEventListener("keydown", (e) => {
          // In a Form, Enter sends the form (the browser does, through its
          // submit button; without one, here).
          if (e.key === "Enter" && d.form) { if (!d.form.querySelector('button[type="submit"]')) { e.preventDefault(); d.form.requestSubmit(); } }
          else if (e.key === "Enter" && rec.v.on.onSubmit) rec.v.on.onSubmit(d.value);
        });
        break;
      case "Game":
        // A game in this box: its frame function runs each frame (the newest one).
        __ely.game._embed(d, (dt) => rec.v.on.onFrame && rec.v.on.onFrame(dt));
        break;
      case "Video":
        watchVideo(rec, d);
        break;
      case "Slider":
        d.type = "range";
        d.step = "any";
        d.addEventListener("input", () => fire(rec, "onChange", Number(d.value)));
        break;
    }
  }

  // A Video: each draw says what it should do now, and what the player does
  // goes back as events. Only a change since the last draw is acted on, so
  // the player's own controls aren't undone by the next one.
  function watchVideo(rec, d) {
    const p = (rec.video = { src: null, asked: null, askedPlaying: false, on: false, told: 0, ready: false, timer: 0 });
    d.playsInline = true;
    d.preload = "auto";
    p.tell = () => {
      // (Not while another video loads: its 0 isn't where the player is.)
      if (!p.ready) return;
      p.told = Math.round(d.currentTime * 1000) / 1000;
      fire(rec, "onTime", p.told);
    };
    const tick = (go) => {
      clearInterval(p.timer);
      if (go) p.timer = setInterval(() => (d.isConnected ? !d.seeking && p.tell() : (clearInterval(p.timer), d.pause())), 100);
    };
    const now = (on) => {
      if (p.on === on || !p.ready) return;
      p.on = on;
      fire(rec, "onPlaying", on);
    };
    p.fail = (why) => {
      if (!p.src) return;
      p.ready = p.on = false;
      tick(false);
      fire(rec, "onError", why);
    };
    p.play = () => {
      const src = p.src;
      // (A browser may refuse a video with sound before the first click.)
      const going = d.play();
      if (going) going.catch((e) => { if (e.name === "NotAllowedError" && p.src === src) now(false); });
    };
    // Where to go: exactly there, once the video is ready.
    p.seek = (t) => {
      if (!p.ready) return;
      d.currentTime = Math.max(0, Number.isFinite(d.duration) ? Math.min(t, d.duration) : t);
      p.told = t;
    };
    d.addEventListener("loadedmetadata", () => {
      p.ready = true;
      d.playbackRate = d.defaultPlaybackRate;
      fire(rec, "onReady", { duration: Number.isFinite(d.duration) ? d.duration : 0, width: d.videoWidth, height: d.videoHeight });
      if (p.asked > 0) p.seek(p.asked);
      if (p.on) p.play();
    });
    d.addEventListener("seeked", () => { if (!d.ended) p.tell(); });
    d.addEventListener("play", () => { tick(true); now(true); });
    d.addEventListener("pause", () => {
      tick(false);
      if (d.ended || !p.ready) return;
      now(false);
      if (!d.seeking) p.tell();
    });
    d.addEventListener("ended", () => {
      tick(false);
      if (!p.ready) return;
      p.on = false;
      p.tell();
      fire(rec, "onEnd");
    });
    d.addEventListener("error", () => {
      const e = d.error;
      p.fail(e && e.code === 2 ? "the connection stopped" : e && e.code === 3 ? "the video is damaged" + (e.message ? ": " + e.message : "") : "the browser can't play " + p.src + (e && e.message ? ": " + e.message : ""));
    });
  }

  function drawVideo(rec, d, a, v) {
    const p = rec.video;
    const src = String(a.src ?? first(v) ?? "");
    const want = typeof a.time === "number" ? a.time : null;
    const play = a.playing === true;
    d.controls = a.controls === true;
    d.muted = a.muted === true;
    d.volume = Math.min(1, Math.max(0, a.volume ?? 1));
    const rate = Math.min(4, Math.max(0.25, a.rate ?? 1));
    if (d.defaultPlaybackRate !== rate) d.playbackRate = d.defaultPlaybackRate = rate;
    d.style.objectFit = a.fit === "cover" || a.fit === "fill" ? a.fit : "contain";
    if (src !== p.src) {
      Object.assign(p, { src, asked: want, askedPlaying: play, on: play, ready: false, told: 0 });
      if (src) d.src = __ely.assetUrl(src);
      else { d.removeAttribute("src"); d.load(); }
      return;
    }
    if (want !== p.asked) {
      p.asked = want;
      if (want !== null && Math.abs(want - p.told) > 0.0005) p.seek(want);
    }
    if (play !== p.askedPlaying) {
      p.askedPlaying = play;
      if (play !== p.on) {
        p.on = play;
        if (!p.ready) return;
        if (play) p.play();
        else d.pause();
      }
    }
  }

  // align and justify, as flexbox says them.
  const ALIGN = { start: "flex-start", center: "center", end: "flex-end", stretch: "stretch" };
  const JUSTIFY = { start: "flex-start", center: "center", end: "flex-end", between: "space-between", around: "space-around", evenly: "space-evenly" };

  function update(rec, v) {
    rec.v = v;
    if (v.name === "React") return reactDraw(rec);
    watchLayout(rec);
    watchScroll(rec);
    watchFiles(rec);
    const d = rec.el || rec.dom, a = v.a;
    const s = d.style;
    // A Checkbox's or a Slider's colour is its box's or its track's.
    const accent = v.name === "Checkbox" || v.name === "Slider";
    s.color = accent ? "" : color(a.color) || "";
    if (accent) s.accentColor = color(a.color) || "";
    s.background = backgroundCss(a.background);
    // opacity, and the colours under the mouse and while pressed.
    s.opacity = typeof a.opacity === "number" ? String(Math.min(1, Math.max(0, a.opacity))) : "";
    // On paper: printed={false} leaves it out; printOnly={true} is only there.
    d.classList.toggle("ely-noprint", a.printed === false);
    d.classList.toggle("ely-printonly", a.printOnly === true);
    const hover = [["hoverBackground", "--ely-hover-bg", backgroundCss], ["hoverColor", "--ely-hover-fg", color], ["pressedBackground", "--ely-press-bg", backgroundCss]];
    for (const [k, name, css] of hover) {
      const has = typeof a[k] === "string";
      if (has) s.setProperty(name, css(a[k])); else s.removeProperty(name);
      d.classList.toggle("ely-" + name.slice(6), has);
    }
    // padding={12}, or by side as in CSS: "12 20", "12 20 8", "12 20 8 4".
    s.padding = typeof a.padding === "string" ? a.padding.trim().split(/\s+/).slice(0, 4).map((n) => px(Number(n.replace(/px$/, "")))).join(" ") : px(a.padding) || "";
    s.width = px(a.width) || "";
    s.height = px(a.height) || "";
    s.cursor = cursorCss(a.cursor);
    // What a screen reader says: description="Close" (an icon-only button),
    // and the state of a toggle (pressed) or of something that opens (expanded).
    aria(d, "aria-label", typeof a.description === "string" ? a.description : null);
    aria(d, "aria-pressed", typeof a.pressed === "boolean" ? String(a.pressed) : null);
    aria(d, "aria-expanded", typeof a.expanded === "boolean" ? String(a.expanded) : null);
    // radius={8}, or each corner as CSS writes them: "14 0 0 14".
    s.borderRadius = typeof a.radius === "string" ? a.radius.trim().split(/\s+/).slice(0, 4).map((n) => px(Number(n.replace(/px$/, ""))) || "0").join(" ") : px(a.radius) || "";
    // Rounded corners clip what's inside (a picture, a <Game>), as a phone's do.
    const clips = a.radius != null && a.radius !== 0 && !(typeof a.radius === "string" && /^[\s0px]*$/.test(a.radius));
    s.overflow = clips ? "hidden" : "";
    d.classList.toggle("ely-clips", clips);
    // focusRing="3 #2e7d32": the ring the keyboard's focus draws (width,
    // then colour); "none" draws none.
    const ring = typeof a.focusRing === "string" ? a.focusRing.trim() : "";
    const ringParts = ring.split(/\s+/), ringW = Number(ringParts[0]);
    s.setProperty("--ely-focus-width", ring && ring !== "none" && Number.isFinite(ringW) ? ringW + "px" : ring === "none" ? "0px" : "");
    const ringC = Number.isFinite(ringW) ? ringParts[1] : ringParts[0];
    if (ring && ring !== "none" && ringC) s.setProperty("--ely-focus", color(ringC)); else s.removeProperty("--ely-focus");
    if (!ring) s.removeProperty("--ely-focus-width");
    s.border = borderCss(a.border);
    s.boxShadow = shadowCss(a.shadow);
    // animate={true}: its size, padding and colours glide when they change.
    s.transition = a.animate === true ? "all .25s cubic-bezier(.33, 1, .68, 1)" : "";
    // grow: its share of the room its Row or Column leaves over.
    const grow = typeof a.grow === "number" && a.grow > 0;
    s.flex = grow ? a.grow + " 1 0" : "";
    s.minWidth = px(a.minWidth) || (grow ? "0" : "");
    s.maxWidth = px(a.maxWidth) || "";
    // A view with a maxWidth fills the width it has, up to that (as
    // SwiftUI's frame(maxWidth:) does), rather than shrinking to its content.
    if (a.maxWidth != null && a.width == null && !grow) s.width = "100%";
    s.minHeight = px(a.minHeight) || "";
    // anchor="pricing": the place nav.go("/#pricing") scrolls to.
    if (d.setAttribute) aria(d, "data-ely-anchor", a.anchor == null ? null : String(a.anchor));
    s.maxHeight = px(a.maxHeight) || "";
    // top, left, right, bottom: pinned to the edges of its Stack.
    const pinned = ["top", "left", "right", "bottom"].some((k) => typeof a[k] === "number");
    d.classList.toggle("ely-pinned", pinned);
    // Pinned to two opposite edges: it spans between them (a canvas
    // otherwise keeps its own size).
    if (d.tagName === "CANVAS" && pinned) {
      if (typeof a.left === "number" && typeof a.right === "number" && a.width == null) s.width = "calc(100% - " + (a.left + a.right) + "px)";
      if (typeof a.top === "number" && typeof a.bottom === "number" && a.height == null) { s.height = "calc(100% - " + (a.top + a.bottom) + "px)"; s.minHeight = "0"; }
    }
    for (const k of ["top", "left", "right", "bottom"]) s[k] = pinned ? px(a[k]) || "" : "";
    const gap = px(a.spacing) || "";
    switch (v.name) {
      case "Svg":
        drawSvg(d, a, s);
        break;
      case "Link": {
        // Its text, or the views it holds (a picture, a pill: not underlined).
        if (!v.children.length) set(d, "textContent", v.values.map(text).join(""));
        d.classList.toggle("ely-link-views", v.children.length > 0);
        const to = typeof a.to === "string" ? a.to : "";
        // "#plans": a section of this screen. Its query's keys and values are encoded on.
        const href = external(to) ? __ely.nav._external(to, a.query) : __ely.nav._href(to, a.query);
        if (d.getAttribute("href") !== href) d.setAttribute("href", href);
        if (external(to)) { d.target = "_blank"; d.rel = "noopener"; } else { d.removeAttribute("target"); d.removeAttribute("rel"); }
        s.fontSize = px(a.size) || "";
        s.fontWeight = typeof a.weight === "number" ? String(Math.round(a.weight)) : a.bold === true ? "bold" : "";
        s.fontFamily = fontCss(a.font);
        s.letterSpacing = px(a.letterSpacing) || "";
        s.textDecoration = a.underline === false ? "none" : a.underline === true ? "underline" : "";
        break;
      }
      case "Span":
        set(d, "textContent", v.values.map(text).join(""));
        s.fontSize = px(a.size) || "";
        s.fontWeight = typeof a.weight === "number" ? String(Math.round(a.weight)) : a.bold === true ? "bold" : "";
        s.fontFamily = fontCss(a.font);
        s.fontStyle = a.italic === true ? "italic" : "";
        s.textDecoration = [a.underline === true && "underline", a.strike === true && "line-through"].filter(Boolean).join(" ");
        // wrap={false}: kept on one line.
        s.whiteSpace = a.wrap === false ? "nowrap" : "";
        // onClick: a button in the line, for the mouse, the keyboard and screen readers.
        d.classList.toggle("ely-clickable", typeof v.on.onClick === "function");
        if (typeof v.on.onClick === "function") {
          if (d.getAttribute("role") !== "button") { d.setAttribute("role", "button"); d.tabIndex = 0; }
          s.cursor = "pointer";
        } else if (d.hasAttribute("role")) {
          d.removeAttribute("role");
          d.removeAttribute("tabindex");
          s.cursor = "";
        }
        break;
      case "Text":
        // Its text, or the Spans it holds (one paragraph).
        if (!v.children.length) set(d, "textContent", v.values.map(text).join(""));
        s.fontSize = px(a.size) || "";
        s.fontWeight = typeof a.weight === "number" ? String(Math.round(a.weight)) : a.bold === true ? "bold" : "";
        s.fontFamily = fontCss(a.font);
        s.letterSpacing = px(a.letterSpacing) || "";
        s.lineHeight = typeof a.lineHeight === "number" ? String(a.lineHeight) : "";
        s.textAlign = a.align === "center" || a.align === "end" || a.align === "start" ? a.align : "";
        s.fontVariantNumeric = a.tabular === true ? "tabular-nums" : "";
        s.textDecoration = a.strike === true ? "line-through" : "";
        linesCss(s, a.lines);
        break;
      case "Button":
        // Its label, or the views it holds (an icon and a label).
        if (!v.children.length) set(d, "textContent", text(a.label ?? first(v) ?? ""));
        // The views it holds are laid out as in a Row: text from the start.
        d.classList.toggle("ely-button-views", v.children.length > 0);
        if (!v.children.length) linesCss(s, a.lines);
        typeCss(s, a);
        // variant="danger": the theme's role for its colour (white text on it,
        // or the theme's `onDanger`).
        if (typeof a.variant === "string" && a.background == null) {
          s.background = "var(" + roleVar(a.variant) + ", " + (variantColours[a.variant] ?? "var(--ely-primary)") + ")";
          if (a.color == null) s.color = "var(" + roleVar("on-" + a.variant) + ", #fff)";
        }
        d.disabled = a.enabled === false || !v.on.onClick;
        // submit: a form's submit button (Enter in its fields presses it).
        d.type = a.submit === true ? "submit" : "button";
        break;
      case "Float":
        floatAt(rec, a.open === true);
        break;
      case "Sheet":
        // The app holds whether it's open (open={...}), or it does.
        if (typeof a.open === "boolean") d._open = a.open;
        else if (d._open === undefined) d._open = false;
        d._peek = typeof a.peek === "number" ? a.peek : 96;
        d._height = typeof a.height === "number" ? a.height : null;
        if (!d._dragging) sheetAt(d, d._open);
        // description names its handle; radius rounds its top corners only;
        // handleColor colours the handle.
        d.firstChild.setAttribute("aria-label", typeof a.description === "string" ? a.description : "Sheet");
        d.removeAttribute("aria-label");
        // radius={28} rounds its top corners; "28 28 0 0" gives each corner.
        s.borderRadius = typeof a.radius === "number" ? a.radius + "px " + a.radius + "px 0 0" : typeof a.radius === "string" ? a.radius.trim().split(/\s+/).slice(0, 4).map((n) => px(Number(n.replace(/px$/, ""))) || "0").join(" ") : "";
        if (typeof a.handleColor === "string") { d.firstChild.style.setProperty("--ely-handle", color(a.handleColor)); d.firstChild.style.setProperty("--ely-handle-opacity", "1"); }
        else { d.firstChild.style.removeProperty("--ely-handle"); d.firstChild.style.removeProperty("--ely-handle-opacity"); }
        // handleSize="40 5": the handle's width and height; spacing: between its views.
        {
          const hs = typeof a.handleSize === "string" ? a.handleSize.trim().split(/\s+/).map(Number) : [];
          if (hs.length === 2 && hs.every(Number.isFinite)) { d.firstChild.style.setProperty("--ely-handle-w", hs[0] + "px"); d.firstChild.style.setProperty("--ely-handle-h", hs[1] + "px"); }
          else { d.firstChild.style.removeProperty("--ely-handle-w"); d.firstChild.style.removeProperty("--ely-handle-h"); }
          d.lastChild.style.gap = typeof a.spacing === "number" ? a.spacing + "px" : "";
        }
        break;
      case "Card":
        // A card that answers a click shows the pointer and lightens under it.
        d.classList.toggle("ely-clickable", typeof v.on.onClick === "function");
        // ...and a button for the keyboard and screen readers.
        if (typeof v.on.onClick === "function") {
          if (d.getAttribute("role") !== "button") { d.setAttribute("role", "button"); d.tabIndex = 0; }
        } else if (d.hasAttribute("role")) {
          d.removeAttribute("role");
          d.removeAttribute("tabindex");
        }
        break;
      case "TextField":
        set(d, "value", String(a.value ?? ""));
        d.placeholder = a.placeholder ?? "";
        typeCss(s, a);
        if (INPUT_MODE[a.keyboard]) d.inputMode = INPUT_MODE[a.keyboard]; else d.removeAttribute("inputmode");
        // maxLength: the most characters it takes; autocomplete: what the
        // browser may fill in ("postal-code", "email", "name", "tel", "one-time-code").
        if (typeof a.maxLength === "number" && a.maxLength > 0) d.maxLength = Math.round(a.maxLength); else d.removeAttribute("maxlength");
        if (typeof a.autocomplete === "string") d.autocomplete = a.autocomplete; else d.removeAttribute("autocomplete");
        // secure: what's typed is hidden (a password).
        d.type = a.secure === true ? "password" : "text";
        // problem: what's wrong with what was typed (shown under it), said by screen readers.
        aria(d, "aria-invalid", typeof a.problem === "string" ? "true" : null);
        // note: the hint under it, said as what describes it while nothing's wrong.
        aria(d, "aria-description", typeof a.problem === "string" ? a.problem : typeof a.note === "string" ? a.note : null);
        break;
      case "Checkbox":
        d.firstChild.checked = a.checked === true;
        s.fontSize = px(a.size) || "";
        set(d.lastChild, "textContent", a.label == null ? "" : text(a.label));
        break;
      case "Switch":
        d.firstChild.checked = a.on === true;
        set(d.lastChild, "textContent", a.label == null ? "" : text(a.label));
        break;
      case "Picker": {
        set(d.firstChild, "textContent", a.label == null ? "" : text(a.label));
        d.firstChild.hidden = a.label == null;
        // size: its text and its label's (the select takes its font from here).
        s.fontSize = px(a.size) || "";
        const sel = d.lastChild;
        const opts = Array.isArray(a.options) ? a.options.map(text) : [];
        if (sel.dataset.opts !== JSON.stringify(opts)) {
          sel.dataset.opts = JSON.stringify(opts);
          sel.replaceChildren(...opts.map((o) => Object.assign(document.createElement("option"), { value: o, textContent: o })));
        }
        set(sel, "value", a.value == null ? "" : text(a.value));
        break;
      }
      case "Slider":
        d.min = String(a.min ?? 0);
        d.max = String(a.max ?? 1);
        d.step = typeof a.step === "number" && a.step > 0 ? String(a.step) : "any";
        set(d, "value", String(a.value ?? 0));
        break;
      case "Video":
        drawVideo(rec, d, a, v);
        break;
      case "Image":
        set(d, "src", __ely.assetUrl(String(a.src ?? first(v) ?? "")));
        // In a box of another shape: all of it seen, unless fit says otherwise.
        s.objectFit = a.fit === "cover" || a.fit === "fill" ? a.fit : "contain";
        break;
      case "Spacer":
        s.flex = a.size == null ? "1" : "";
        s.width = s.height = px(a.size) || "";
        break;
      case "Column":
      case "ListView":
      case "ScrollView":
      case "Row":
        // fill: its views share its height (a component given grow).
        d.classList.toggle("ely-fill", a.fill === true);
        s.gap = gap;
        s.alignItems = ALIGN[a.align] || "";
        s.justifyContent = JUSTIFY[a.justify] || "";
        s.flexWrap = a.wrap === true ? "wrap" : "";
        // A ScrollView that scrolls sideways: its views in a row.
        if (v.name === "ScrollView") d.classList.toggle("ely-sideways", a.horizontal === true);
        break;
      case "Grid":
        s.gap = gap;
        s.gridTemplateColumns = "repeat(" + Math.max(1, Math.round(Number(a.columns) || 1)) + ", minmax(0, 1fr))";
        s.alignItems = ALIGN[a.align] || "";
        break;
      case "Screen":
        // showTitle={false}: the title only names the tab, and the page has
        // no heading for it (an empty, hidden box keeps its place).
        const untitled = a.title == null || a.showTitle === false;
        if (d.firstChild.tagName !== (untitled ? "DIV" : "H1")) d.replaceChild(document.createElement(untitled ? "div" : "h1"), d.firstChild);
        set(d.firstChild, "textContent", untitled ? "" : text(a.title));
        d.firstChild.hidden = untitled;
        // A screen's padding is its views' (16 by default), not around its title.
        d.lastChild.style.padding = d.style.padding;
        d.style.padding = "";
        // A screen's title names the browser's tab too (an inner screen's,
        // drawn after its parent, wins).
        if (a.title != null && document.title !== text(a.title)) document.title = text(a.title);
        break;
    }
    // Only containers hold views; the rest keep the text set above.
    if (CONTAINERS.has(v.name) || v.children.length) children(rec, v.name === "Float" ? d._body : v.name === "Screen" || v.name === "Sheet" ? d.lastChild : d, v.children.flat());
  }

  function set(d, key, value) {
    if (d[key] !== value) d[key] = value;
  }

  // size, weight and font on a Button or a TextField.
  function typeCss(s, a) {
    s.fontSize = px(a.size) || "";
    s.fontWeight = typeof a.weight === "number" ? String(a.weight) : "";
    s.fontFamily = fontCss(a.font);
    s.letterSpacing = px(a.letterSpacing) || "";
    s.fontVariantNumeric = a.tabular === true ? "tabular-nums" : "";
  }
  // keyboard="number": the phone's keyboard for a text field.
  const INPUT_MODE = { number: "numeric", decimal: "decimal", email: "email", phone: "tel", url: "url" };
  // A web address ("https://...", "mailto:..."), not a screen of the app.
  function external(to) { return typeof to === "string" && /^[a-z][a-z0-9+.-]*:/i.test(to); }
  function same(a, b) {
    return a.t === b.t && (a.t === "comp" ? a.cls === b.cls : a.name === b.name && headingOf(a) === headingOf(b) && (a.name !== "React" || (a.a.$m === b.a.$m && a.a.$c === b.a.$c)));
  }

  // ---------- React components (npm imports, RFC 0005) ----------
  // npm.js (the page's bundle of the npm imports) sets __elyNpm: React,
  // createRoot and each import by its name. A React tag's element gets its
  // own root, rendered again with the newest props on each draw (React
  // keeps its state between them) and unmounted once it's gone from the page.
  const reactRoots = new Set();
  function reactDraw(rec) {
    const npm = globalThis.__elyNpm, v = rec.v;
    // Node (specs, the first draw in index.html): the element stays empty.
    if (!npm) return;
    const React = npm.React;
    let C = npm.modules[v.a.$m];
    for (const part of String(v.a.$c).split(".")) C = C == null ? undefined : C[part];
    if (C == null && v.a.$c === "default") C = npm.modules[v.a.$m];
    if (C == null) {
      if (!rec.warned) console.warn("`" + v.a.$m + "` has no component `" + v.a.$c + "`");
      rec.warned = true;
      return;
    }
    const props = {};
    for (const k in v.a) if (k !== "$m" && k !== "$c" && k !== "key") props[k] = v.a[k] == null ? undefined : v.a[k];
    // A callback calls the newest handler, so the app draws again after it.
    for (const k in v.on) if (k !== "$bind") props[k] = (...xs) => { const f = rec.v.on[k]; return f ? f(xs.length > 0 ? xs[0] : null) : undefined; };
    const kids = v.values.map((x) => __ely.show(x));
    // Damn's own views inside it: drawn by Damn into an element that
    // React holds as a child.
    const views = v.children.flat();
    if (views.length) {
      if (!rec.slot) {
        rec.slot = document.createElement("div");
        rec.slot.className = "ely-react-views";
        rec.slot.style.display = "contents";
      }
      children(rec, rec.slot, views);
      if (!npm.Slot) {
        npm.Slot = ({ el }) => React.createElement("div", { style: { display: "contents" }, ref: (d) => { if (d && el.parentNode !== d) d.appendChild(el); } });
      }
      kids.push(React.createElement(npm.Slot, { el: rec.slot, key: "$ely" }));
    }
    if (!rec.root) {
      rec.root = npm.createRoot(rec.dom);
      reactRoots.add(rec);
    }
    rec.root.render(React.createElement(C, props, ...kids));
  }
  // Unmount the React roots whose element has left the page.
  function reactSweep() {
    for (const r of reactRoots) {
      if (!r.dom.isConnected) {
        reactRoots.delete(r);
        const root = r.root;
        queueMicrotask(() => root.unmount());
      }
    }
  }
  const SVG = "http://www.w3.org/2000/svg";
  // An Svg: its path, line and fill, in the room its viewBox (or the path's
  // own bounds) gives, scaled to fit its width and height.
  // An Svg's layers: its own path, or each of `paths` (a record of a path and
  // how it's drawn: stroke, strokeWidth, fill, dash), in order.
  function svgLayers(a) {
    const one = (r) => ({ path: typeof r.path === "string" ? r.path : "", stroke: r.stroke, strokeWidth: r.strokeWidth, fill: r.fill, dash: r.dash });
    return Array.isArray(a.paths) ? a.paths.filter((r) => r && typeof r === "object").map(one) : [one(a)];
  }
  function drawSvg(d, a, s) {
    const attr = (el, k, v) => { if (v == null) { if (el.hasAttribute(k)) el.removeAttribute(k); } else if (el.getAttribute(k) !== v) el.setAttribute(k, v); };
    const layers = svgLayers(a);
    while (d.childNodes.length < layers.length) d.appendChild(document.createElementNS(SVG, "path"));
    while (d.childNodes.length > Math.max(1, layers.length)) d.lastChild.remove();
    const reach = [];
    layers.forEach((l, i) => {
      const p = d.childNodes[i];
      attr(p, "d", l.path);
      const line = l.stroke != null ? color(l.stroke) : null;
      const sw = typeof l.strokeWidth === "number" ? l.strokeWidth : 1;
      reach[i] = line ? sw / 2 : 0;
      attr(p, "stroke", line || "none");
      attr(p, "stroke-width", String(sw));
      attr(p, "stroke-linecap", "round");
      attr(p, "stroke-linejoin", "round");
      attr(p, "stroke-dasharray", typeof l.dash === "string" && l.dash.trim() ? l.dash.trim() : null);
      attr(p, "fill", l.fill === "none" ? "none" : l.fill != null ? color(l.fill) : line ? "none" : "currentColor");
    });
    if (!layers.length) attr(d.firstChild, "d", "");
    const fit = (box) => {
      d._box = box;
      attr(d, "viewBox", box.join(" "));
      const w = typeof a.width === "number" ? a.width : null, h = typeof a.height === "number" ? a.height : null;
      const ratio = box[3] > 0 ? box[2] / box[3] : 1;
      // stretch: as wide as its parent, as tall as its viewBox's shape makes it.
      if (a.stretch === true) { s.width = "100%"; s.height = "auto"; s.aspectRatio = String(ratio); return; }
      s.aspectRatio = "";
      s.width = (w ?? (h != null ? h * ratio : box[2])) + "px";
      s.height = (h ?? (w != null ? w / ratio : box[3])) + "px";
    };
    const given = typeof a.viewBox === "string" ? a.viewBox.trim().split(/[\s,]+/).map(Number) : null;
    if (given && given.length === 4 && given.every((n) => Number.isFinite(n))) fit(given);
    // The paths' own bounds, each with room for half its line, once they're
    // on the page (the last ones meanwhile, so it doesn't jump).
    else {
      if (d._box) fit(d._box);
      queueMicrotask(() => {
        if (!d.isConnected) return;
        let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
        layers.forEach((_, i) => {
          const b = d.childNodes[i].getBBox(), m = reach[i];
          x0 = Math.min(x0, b.x - m); y0 = Math.min(y0, b.y - m);
          x1 = Math.max(x1, b.x + b.width + m); y1 = Math.max(y1, b.y + b.height + m);
        });
        if (Number.isFinite(x0)) fit([x0, y0, x1 - x0, y1 - y0]);
      });
    }
  }
  // A Sheet: a handle (a button: a tap opens or closes it, a drag moves it),
  // then a body its views scroll in.
  // A <Float> floats in a Document Picture-in-Picture window (Chrome and
  // Edge): its body moves there, keeping its views and their listeners, with
  // the page's styles copied in. One floats at a time. Where none can (other
  // browsers, a window refused, another floating), onUnavailable runs.
  let floating = null;
  function floatAt(rec, open) {
    const d = rec.dom;
    if (open === (d._floating === true)) return;
    d._floating = open;
    if (!open) { floatBack(d); return; }
    const unavailable = () => queueMicrotask(() => { if (rec.v.on.onUnavailable) rec.v.on.onUnavailable(); });
    const pip = window.documentPictureInPicture;
    if (!pip || typeof pip.requestWindow !== "function" || floating) { unavailable(); return; }
    const a = rec.v.a || {};
    const size = {};
    if (typeof a.width === "number") size.width = Math.round(a.width);
    if (typeof a.height === "number") size.height = Math.round(a.height);
    pip.requestWindow(size).then((w) => {
      if (!d._floating || floating) { w.close(); return; }
      for (const sheet of document.styleSheets) {
        try {
          const st = w.document.createElement("style");
          st.textContent = [...sheet.cssRules].map((r) => r.cssText).join("\n");
          w.document.head.append(st);
        } catch (_) {
          if (sheet.href) { const l = w.document.createElement("link"); l.rel = "stylesheet"; l.href = sheet.href; w.document.head.append(l); }
        }
      }
      const root = document.documentElement;
      w.document.documentElement.className = root.className;
      if (root.getAttribute("style")) w.document.documentElement.setAttribute("style", root.getAttribute("style"));
      w.document.body.className = document.body.className;
      w.document.body.style.margin = "0";
      w.document.title = document.title;
      w.document.body.append(d._body);
      d._pip = w;
      floating = d;
      // The user closed it: the views come back, and onClose runs (the app
      // then sets open to false).
      w.addEventListener("pagehide", () => {
        if (d._pip !== w) return;
        d._pip = null;
        floating = null;
        d.append(d._body);
        if (rec.v.on.onClose) rec.v.on.onClose();
      });
    }, () => { if (d._floating) unavailable(); });
  }
  function floatBack(d) {
    const w = d._pip;
    if (!w) return;
    d._pip = null;
    if (floating === d) floating = null;
    d.append(d._body);
    w.close();
  }

  function sheet(rec) {
    const d = rec.dom;
    const handle = document.createElement("div");
    handle.className = "ely-sheet-handle";
    handle.setAttribute("role", "button");
    handle.tabIndex = 0;
    handle.setAttribute("aria-label", "Sheet");
    const body = document.createElement("div");
    body.className = "ely-sheet-body";
    d.append(handle, body);
    const set = (open) => {
      d._open = open;
      sheetAt(d, open);
      fire(rec, "onChange", open);
    };
    let start = null, moved = false;
    handle.addEventListener("pointerdown", (e) => {
      start = { y: e.clientY, h: d.getBoundingClientRect().height, t: performance.now() };
      moved = false;
      handle.setPointerCapture(e.pointerId);
    });
    handle.addEventListener("pointermove", (e) => {
      if (!start) return;
      const dy = start.y - e.clientY;
      if (Math.abs(dy) > 4) moved = true;
      if (!moved) return;
      d._dragging = true;
      d.style.transition = "none";
      start.at = Math.max(d._peek, Math.min(openHeight(d), start.h + dy));
      d.style.height = start.at + "px";
    });
    const end = (e) => {
      if (!start) return;
      const s = start;
      start = null;
      d._dragging = false;
      d.style.transition = "";
      if (!moved) return set(!d._open);
      // Where it's let go (as the drag last put it: the page may not have
      // drawn that yet), or which way it was flung.
      const h = s.at ?? s.h, speed = (s.y - e.clientY) / Math.max(1, performance.now() - s.t);
      set(Math.abs(speed) > 0.5 ? speed > 0 : h > (d._peek + openHeight(d)) / 2);
    };
    handle.addEventListener("pointerup", end);
    handle.addEventListener("pointercancel", end);
    handle.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); set(!d._open); }
    });
  }
  function openHeight(d) {
    const room = d.offsetParent ? d.offsetParent.getBoundingClientRect().height : innerHeight;
    return d._height ?? room * 0.85;
  }
  function sheetAt(d, open) {
    d.style.height = (open ? openHeight(d) : d._peek) + "px";
    aria(d.firstChild, "aria-expanded", open ? "true" : "false");
    d.classList.toggle("ely-sheet-open", open);
  }
  function aria(d, name, value) {
    if (value == null) { if (d.hasAttribute(name)) d.removeAttribute(name); }
    else if (d.getAttribute(name) !== value) d.setAttribute(name, value);
  }
  function headingOf(v) {
    const h = (v.name === "Text" || v.name === "Button" || v.name === "Card") && v.a ? v.a.heading : null;
    return typeof h === "number" && h >= 1 && h <= 6 ? Math.round(h) : 0;
  }

  // Patch a record to show `v`: the same kind of thing is updated in place.
  function patch(rec, v) {
    if (!same(rec.v, v)) return create(v);
    if (v.t === "comp") {
      if (!rec.inst) {
        rec.v = v;
        return v.cls.cls ? create(v) : rec;
      }
      rec.v = v;
      rec.inst.props = v.props;
      const kid = patch(rec.kid, rec.inst.render());
      if (kid !== rec.kid) rec.kid.dom.replaceWith(kid.dom);
      rec.kid = kid;
      rec.dom = kid.dom;
      return rec;
    }
    update(rec, v);
    return rec;
  }

  // A child with a `key` takes the old child with the same key (and kind),
  // wherever it was; the rest go by position among those without keys.
  function children(rec, parent, vs) {
    const old = rec.kids;
    const byKey = new Map();
    const loose = [];
    for (const k of old) {
      if (k.v.key != null && !byKey.has(__ely.show(k.v.key))) byKey.set(__ely.show(k.v.key), k);
      else loose.push(k);
    }
    let n = 0;
    const next = vs.map((v) => {
      const k = v.key != null ? byKey.get(__ely.show(v.key)) : undefined;
      if (k !== undefined) {
        byKey.delete(__ely.show(v.key));
        return patch(k, v);
      }
      if (v.key == null && n < loose.length) return patch(loose[n++], v);
      return create(v);
    });
    // What the runtime puts in place of a view (a <Game> view's WebGPU
    // canvas, right after it) isn't one of the views, wherever it is.
    const over = parent.$elyOvers || 0;
    const at = over ? (i) => [...parent.childNodes].filter((n) => !n.$elyOver)[i] : (i) => parent.childNodes[i];
    next.forEach((k, i) => {
      const here = at(i);
      if (here !== k.dom) {
        if (here) parent.insertBefore(k.dom, here);
        else parent.appendChild(k.dom);
      }
      // A control takes the row's free width, unless it's given a width of its own.
      if (k.v.t === "el") k.dom.classList.toggle("ely-wide", WIDE.has(k.v.name) && typeof k.v.a.width !== "number");
    });
    // What the runtime lays over a view (a <Game> view's WebGPU canvas)
    // stays after the views, and isn't theirs to remove.
    for (let extra = at(next.length); extra; extra = at(next.length)) {
      // A <Float> that goes away takes its floating window with it.
      if (floating && extra.contains && extra.contains(floating)) floatBack(floating);
      extra.remove();
    }
    rec.kids = next;
  }

  // ---------- the app ----------
  let root = null;
  let host = null;

  // ---------- lazy components ----------
  // A component the page may not show at first comes in its own file (the
  // compiler splits it out). The file loads the first time it's shown, or
  // before, once the page has nothing else to do; then the page draws again.
  const lazies = [];
  function lazy(load, shared) {
    const stub = {
      lazy: true,
      cls: null,
      loading: null,
      load() {
        if (!this.loading) {
          this.loading = load().then(
            (m) => { this.cls = m.default(shared()); render(); },
            (e) => { this.loading = null; console.error("Damn: couldn't load a part of the page", e); },
          );
        }
        return this.loading;
      },
    };
    lazies.push(stub);
    return stub;
  }

  function render() {
    if (!root) return;
    const r = patch(root, root.v);
    if (r !== root) {
      root.dom.replaceWith(r.dom);
      root = r;
    }
    bar.update();
    inspector.draw();
    seekSection();
    if (reactRoots.size) reactSweep();
  }

  // After nav.go("/pricing#plans"), nav.scrollTo("plans") or an address
  // with a section: the view with anchor="plans" scrolls to the top, once
  // it's drawn (it waits through a launch screen).
  function seekSection() {
    const s = __ely.nav && __ely.nav._seek ? __ely.nav._seek() : null;
    if (s == null || typeof document.querySelector !== "function") return;
    const at = [...document.querySelectorAll("[data-ely-anchor]")].find((e) => e.getAttribute("data-ely-anchor") === s.name);
    if (!at) return;
    __ely.nav._seeked();
    if (at.scrollIntoView) at.scrollIntoView({ block: "start", behavior: s.smooth ? "smooth" : "auto" });
  }

  // ---------- time travel ----------
  const history = {
    enabled: false,
    changes: [],
    cursor: 0,
    restoring: false,
    record(c) {
      if (this.cursor < this.changes.length) this.changes.splice(this.cursor);
      const last = this.changes[this.changes.length - 1];
      if (c.typing && last && last.typing && last.label === c.label && last.owner === c.owner) last.after = c.after;
      else this.changes.push(c);
      this.cursor = this.changes.length;
    },
    put(owner, s) {
      this.restoring = true;
      try {
        owner.$restore(copy(s));
      } finally {
        this.restoring = false;
      }
    },
    back() {
      if (this.cursor === 0) return;
      this.cursor--;
      this.put(this.changes[this.cursor].owner, this.changes[this.cursor].before);
      render();
    },
    forward() {
      if (this.cursor >= this.changes.length) return;
      this.put(this.changes[this.cursor].owner, this.changes[this.cursor].after);
      this.cursor++;
      render();
    },
    goTo(n) {
      while (this.cursor > n && this.cursor > 0) this.back();
      while (this.cursor < n && this.cursor < this.changes.length) this.forward();
    },
    clear() {
      this.changes = [];
      this.cursor = 0;
      render();
    },
  };

  // A deep copy that keeps shared values shared (like the Dart runtime's).
  function copy(v, seen = new Map()) {
    if (v === null || typeof v !== "object" || Object.isFrozen(v)) return v;
    if (seen.has(v)) return seen.get(v);
    if (Array.isArray(v)) {
      const out = [];
      seen.set(v, out);
      for (const x of v) out.push(copy(x, seen));
      return out;
    }
    if (v instanceof Set) {
      const out = new Set();
      seen.set(v, out);
      for (const x of v) out.add(copy(x, seen));
      return out;
    }
    if (v instanceof Map) {
      const out = new Map();
      seen.set(v, out);
      for (const [k, x] of v) out.set(k, copy(x, seen));
      return out;
    }
    const out = Object.create(Object.getPrototypeOf(v));
    seen.set(v, out);
    for (const k of Object.keys(v)) out[k] = copy(v[k], seen);
    return out;
  }

  // A change to a component's state, from an event: re-render after it.
  function change(owner, label, fn, typing = false) {
    if (!history.enabled || history.restoring) {
      fn();
      render();
      return;
    }
    const before = copy(owner.$state());
    fn();
    const after = copy(owner.$state());
    render();
    if (__ely.show(before) === __ely.show(after)) return;
    // (A video's time, ten times a second, is one change too.)
    history.record({ label, owner, before, after, typing: typing || label.endsWith(": Video onTime") || label.endsWith(" onScroll") });
    bar.update();
  }

  // Damn's dev tools sit in one dock in the page's corner: the steps
  // through the changes, and (in a debug build) the inspector's button. Its
  // mark folds it down to a dot, out of the page's way, and opens it again.
  const svgOf = (box, paths) => {
    const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    for (const [k, v] of Object.entries({ viewBox: box, width: "14", height: "14", "aria-hidden": "true", fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round" })) icon.setAttribute(k, v);
    for (const d of paths) {
      const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
      p.setAttribute("d", d);
      icon.append(p);
    }
    return icon;
  };
  const dock = {
    el: null,
    get() {
      if (this.el) return this.el;
      const el = document.createElement("div");
      el.className = "ely-dock";
      el.setAttribute("role", "toolbar");
      el.setAttribute("aria-label", "Damn's dev tools");
      const mark = document.createElement("button");
      mark.className = "ely-dock-mark";
      mark.title = "Fold Damn's dev tools away";
      mark.setAttribute("aria-label", mark.title);
      mark.setAttribute("aria-expanded", "true");
      mark.onclick = () => {
        const folded = el.classList.toggle("ely-dock-folded");
        mark.title = folded ? "Open Damn's dev tools" : "Fold Damn's dev tools away";
        mark.setAttribute("aria-label", mark.title);
        mark.setAttribute("aria-expanded", String(!folded));
      };
      el.append(mark);
      document.body.appendChild(el);
      this.el = el;
      return el;
    },
  };

  // The steps through the changes: "2 of 5 · App · Button onClick".
  const bar = {
    el: null,
    update() {
      if (!history.enabled || !host) return;
      if (!this.el) {
        this.el = document.createElement("div");
        this.el.className = "ely-timebar";
        this.el.setAttribute("role", "group");
        this.el.setAttribute("aria-label", "Step through changes");
        const back = document.createElement("button");
        back.title = "Undo the last change";
        back.setAttribute("aria-label", "Undo the last change");
        back.append(svgOf("0 0 24 24", ["M15 6l-6 6 6 6"]));
        back.onclick = () => history.back();
        const label = document.createElement("span");
        label.className = "ely-timebar-label";
        const fwd = document.createElement("button");
        fwd.title = "Redo the change";
        fwd.setAttribute("aria-label", "Redo the change");
        fwd.append(svgOf("0 0 24 24", ["M9 6l6 6-6 6"]));
        fwd.onclick = () => history.forward();
        this.el.append(back, label, fwd);
        const d = dock.get();
        d.insertBefore(this.el, d.children[1] || null);
      }
      const [back, label, fwd] = this.el.children;
      this.el.hidden = history.changes.length === 0;
      back.disabled = history.cursor === 0;
      fwd.disabled = history.cursor >= history.changes.length;
      const c = history.changes[Math.max(history.cursor - 1, 0)];
      const count = document.createElement("b");
      count.textContent = history.cursor + " of " + history.changes.length;
      const what = history.cursor ? " " + String(c.label).replace(": ", " · ") : " before the first change";
      label.replaceChildren(count, document.createTextNode(what));
      label.title = count.textContent + what;
    },
  };

  // <debug> (a release build has a stub in place of this part: see js.rs)
  // ---------- the inspector (debug builds) ----------
  // A panel over the page: frames a second, the components with their
  // state, the program's top-level values, and errors at their Damn
  // line. Opened by its "Inspect · Damn" button or Alt+Shift+D; a release build has none.
  const inspector = {
    el: null,
    open: false,
    frames: 0,
    fps: 0,
    errors: [],
    map: undefined,
    start() {
      if (!history.enabled || !host || this.el) return;
      const button = document.createElement("button");
      button.className = "ely-inspect-button";
      // (Made of elements, not markup: the page's first draw, made ahead on
      // Node, has no innerHTML.)
      const words = document.createElement("span");
      words.textContent = "Inspect";
      button.append(svgOf("0 0 24 24", ["M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14z", "M20 20l-4-4"]), words);
      button.title = "Damn's inspector, in development builds only (Alt+Shift+D)";
      button.setAttribute("aria-label", "Open the inspector");
      button.setAttribute("aria-expanded", "false");
      button.onclick = () => this.toggle();
      this.button = button;
      this.el = document.createElement("aside");
      this.el.className = "ely-inspector";
      this.el.hidden = true;
      this.el.setAttribute("aria-label", "Inspector");
      dock.get().append(button);
      document.body.append(this.el);
      document.addEventListener("keydown", (e) => {
        if (e.altKey && e.shiftKey && e.code === "KeyD") {
          e.preventDefault();
          this.toggle();
        } else if (e.key === "Escape" && this.open) {
          this.toggle(false);
        }
      });
      const tick = () => {
        this.frames++;
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
      setInterval(() => {
        this.fps = this.frames * 2;
        this.frames = 0;
        if (this.open) this.draw();
      }, 500);
      addEventListener("error", (e) => this.fail(e.error || e.message));
      addEventListener("unhandledrejection", (e) => this.fail(e.reason));
    },
    // The panel's insides, made when it first opens: until then the page
    // holds no field or text of the inspector's.
    build() {
      if (this.body) return;
      // Its head stays as the body below is drawn again: the filter keeps
      // what's typed in it, and the close button its focus.
      const head = document.createElement("div");
      head.className = "ely-inspector-head";
      const title = document.createElement("h2");
      title.textContent = "Inspector";
      this.title = document.createElement("span");
      this.title.className = "ely-inspector-fps";
      this.title.title = "Frames drawn a second";
      const close = document.createElement("button");
      close.className = "ely-inspector-close";
      close.append(svgOf("0 0 24 24", ["M6 6l12 12", "M18 6L6 18"]));
      close.title = "Close (Esc)";
      close.setAttribute("aria-label", "Close the inspector");
      close.onclick = () => this.toggle(false);
      const filter = document.createElement("input");
      filter.type = "search";
      filter.className = "ely-inspector-filter";
      filter.placeholder = "Filter by name";
      filter.setAttribute("aria-label", "Filter components and values by name");
      filter.oninput = () => { this.filter = filter.value.trim().toLowerCase(); this.draw(); };
      head.append(title, this.title, close, filter);
      this.body = document.createElement("div");
      this.body.className = "ely-inspector-body";
      // A long value opens to show all of it; it stays open as it's drawn again.
      this.body.addEventListener("toggle", (e) => {
        const d = e.target;
        if (!d || d.tagName !== "DETAILS") return;
        if (d.open) this.opened.add(d.dataset.key); else this.opened.delete(d.dataset.key);
        if (d.open) this.fill(d);
      }, true);
      this.el.append(head, this.body);
    },
    filter: "",
    opened: new Set(),
    full: new Map(),
    toggle(open) {
      this.open = typeof open === "boolean" ? open : !this.open;
      if (this.open) this.build();
      this.el.hidden = !this.open;
      // The dock moves beside the panel, so its button can close it too.
      this.button.classList.toggle("ely-inspect-open", this.open);
      dock.get().classList.toggle("ely-dock-beside", this.open);
      this.button.setAttribute("aria-label", this.open ? "Close the inspector" : "Open the inspector");
      this.button.setAttribute("aria-expanded", String(this.open));
      if (this.open) this.draw();
    },
    // A long value's whole text, put in once it's opened.
    fill(d) {
      const text = this.full.get(d.dataset.key);
      const pre = d.querySelector("pre");
      if (pre && text !== undefined && pre.textContent !== text) pre.textContent = text.length > 100000 ? text.slice(0, 100000) + "\n… " + (text.length - 100000) + " more characters" : text;
    },
    fail(err) {
      const message = err && err.message ? err.message : String(err);
      const entry = { message, where: "" };
      this.errors.push(entry);
      if (this.errors.length > 20) this.errors.shift();
      this.place(err && err.stack ? String(err.stack) : "").then((where) => {
        entry.where = where;
        if (this.open) this.draw();
      });
      if (this.open) this.draw();
    },
    // The Damn file and line of the first frame of a stack in the page's
    // own script, read from its source map.
    // (The runtime's own frames have no Damn line: the first that has one.)
    async place(stack) {
      const frames = [...stack.matchAll(/([^\s()@]+\.js):(\d+):(\d+)/g)];
      if (!frames.length) return "";
      try {
        if (this.map === undefined) {
          const text = await (await fetch(frames[0][1] + ".map")).text();
          this.map = JSON.parse(text);
        }
        for (const m of frames) {
          const found = this.map && lookup(this.map, Number(m[2]) - 1, Number(m[3]) - 1);
          if (found) return found.file + ":" + (found.line + 1);
        }
        return "";
      } catch {
        this.map = null;
        return "";
      }
    },
    draw() {
      if (!this.open) return;
      // What's open as it is: a value just opened hasn't been told of yet
      // (its "toggle" comes a moment later, maybe after this).
      for (const d of this.body.querySelectorAll("details[data-key]")) {
        if (d.open) this.opened.add(d.dataset.key); else this.opened.delete(d.dataset.key);
      }
      const parts = [];
      const f = this.filter;
      const full = new Map();
      // A value past a line is shortened; a click opens it in full.
      const row = (key, k, v) => {
        // Text in quotes, so an empty one still shows.
        const text = typeof v === "string" ? JSON.stringify(v) : __ely.show(v);
        if (text.length <= 120) return `<div class="ely-row-kv" title="${esc(text)}"><b>${esc(k)}</b><span>${esc(text)}</span></div>`;
        full.set(key, text);
        const open = this.opened.has(key);
        return `<details class="ely-row-kv" data-key="${esc(key)}"${open ? " open" : ""}><summary><b>${esc(k)}</b><span>${esc(text.slice(0, 100))}…</span><small>${text.length} characters</small></summary><pre></pre></details>`;
      };
      this.title.textContent = this.fps + " fps";
      parts.push("<h3>Components</h3>");
      const walk = (rec, depth, path) => {
        if (!rec) return;
        if (rec.inst) {
          const name = (rec.inst.constructor.name || "Component").replace(/^ely_/, "");
          const here = path + "/" + name;
          const named = !f || name.toLowerCase().includes(f);
          const rows = Object.entries(rec.inst.$state()).filter(([k]) => named || k.toLowerCase().includes(f));
          if (named || rows.length) {
            parts.push(`<div class="ely-comp" style="margin-left:${depth * 14}px">${esc(name)}</div>`);
            if (rows.length) parts.push(`<div class="ely-rows" style="margin-left:${depth * 14 + 4}px">${rows.map(([k, v]) => row(here + "." + k, k, v)).join("")}</div>`);
          }
          walk(rec.kid, depth + 1, here);
        } else if (rec.kids) {
          rec.kids.forEach((k, i) => walk(k, depth, path + "/" + i));
        } else if (rec.kid) {
          walk(rec.kid, depth, path);
        }
      };
      walk(root, 0, "");
      const globals = __ely.globals();
      const shown = globals ? Object.entries(globals).filter(([k]) => !f || k.toLowerCase().includes(f)) : [];
      if (shown.length) {
        parts.push("<h3>Top-level values</h3>");
        parts.push(`<div class="ely-rows">${shown.map(([k, v]) => row("$" + k, k, v)).join("")}</div>`);
      }
      parts.push(`<h3>Errors${this.errors.length ? ` <span class="ely-count">${this.errors.length}</span>` : ""}</h3>`);
      if (!this.errors.length) parts.push(`<div class="ely-none">No errors</div>`);
      for (const e of this.errors) parts.push(`<div class="ely-err">${esc(e.message)}${e.where ? `<small>${esc(e.where)}</small>` : ""}</div>`);
      this.full = full;
      this.body.innerHTML = parts.join("");
      for (const d of this.body.querySelectorAll("details[open]")) this.fill(d);
    },
  };
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

  // (An error the program is told of says its line too.)
  __ely.hooks.place = (stack) => inspector.place(stack);

  // A source map's mappings: the source position of a generated one.
  function lookup(map, line, col) {
    const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let src = 0, sLine = 0, sCol = 0, best = null;
    const lines = map.mappings.split(";");
    for (let l = 0; l < lines.length && l <= line; l++) {
      let gCol = 0;
      for (const seg of lines[l].split(",")) {
        if (!seg) continue;
        const vals = [];
        let value = 0, shift = 0;
        for (const ch of seg) {
          const d = B64.indexOf(ch);
          value += (d & 31) << shift;
          if (d & 32) shift += 5;
          else {
            vals.push(value & 1 ? -(value >> 1) : value >> 1);
            value = 0;
            shift = 0;
          }
        }
        gCol += vals[0];
        if (vals.length >= 4) {
          src += vals[1];
          sLine += vals[2];
          sCol += vals[3];
          if (l === line && gCol <= col) best = { file: map.sources[src], line: sLine };
          else if (l === line && !best) best = { file: map.sources[src], line: sLine };
        }
      }
    }
    return best;
  }
  // </debug>

  const STYLE = `
    /* A view's width and height hold its padding and border, as on every other target. */
    .ely-app, .ely-app * { box-sizing: border-box; }
    body:has(> .ely-app), body.ely-app { margin: 0; }
    #app.ely-app { min-height: 100vh; min-height: 100dvh; box-sizing: border-box; display: flex; flex-direction: column; }
    .ely-app { font: 16px/1.4 var(--ely-font, system-ui, -apple-system, "Segoe UI", sans-serif); color: var(--ely-text, #1c1b1f); background: var(--ely-background, transparent); }
    .ely-screen > h1 { font-size: 22px; font-weight: 400; margin: 0; padding: 16px; }
    .ely-screen-body, .ely-column, .ely-listview, .ely-scrollview { display: flex; flex-direction: column; align-items: flex-start; }
    .ely-screen-body { padding: 0 16px 16px; gap: 4px; }
    .ely-screen > [hidden] + .ely-screen-body { padding-top: 16px; }
    /* A sheet is over the views before it, and under those after it, in its Stack and in the ones around it. */
    .ely-stack:has(> .ely-sheet) { align-self: stretch; isolation: isolate; }
    .ely-stack > .ely-sheet ~ * { z-index: 1; }
    .ely-sheet { position: absolute; left: 0; right: 0; bottom: 0; display: flex; flex-direction: column; background: var(--ely-surface, #fff); color: var(--ely-text, inherit); border-radius: 16px 16px 0 0; box-shadow: 0 -4px 24px rgba(0,0,0,.12); transition: height .25s cubic-bezier(.2,.8,.2,1); overflow: hidden; z-index: 1; }
    .ely-drop-over { outline: 2px dashed var(--ely-primary, #2563eb); outline-offset: -2px; }
    .ely-sheet-handle { flex: none; height: 24px; display: flex; align-items: center; justify-content: center; cursor: grab; touch-action: none; }
    .ely-sheet-handle::before { content: ""; width: var(--ely-handle-w, 36px); height: var(--ely-handle-h, 4px); border-radius: 999px; background: var(--ely-handle, currentColor); opacity: var(--ely-handle-opacity, .25); }
    .ely-sheet-body { flex: 1; overflow: auto; display: flex; flex-direction: column; align-items: stretch; gap: 8px; padding: 0 16px 16px; }
    .ely-listview > * { content-visibility: auto; contain-intrinsic-size: auto 48px; }
    .ely-scrollview { overflow: auto; }
    .ely-scrollview.ely-sideways { flex-direction: row; align-items: center; max-width: 100%; min-width: 0; overflow-x: auto; align-self: stretch; contain: inline-size; }
    /* What scrolls keeps its size: a Sheet's and a ScrollView's views aren't squeezed. */
    .ely-sheet-body > *, .ely-scrollview > * { flex-shrink: 0; }
    .ely-row { display: flex; align-items: center; width: 100%; box-sizing: border-box; }
    .ely-row > .ely-wide { flex: 1; }
    /* A Row in a Row is as wide as what it holds, so a group can sit at one end. */
    .ely-row > .ely-row { width: auto; }
    .ely-screen-body > .ely-row, .ely-screen-body > .ely-wide { align-self: stretch; }
    .ely-text { margin: 0; font-size: inherit; font-weight: inherit; }
    @media not print { .ely-printonly { display: none !important; } }
    @media print { .ely-noprint { display: none !important; } }
    .ely-hover-bg, .ely-hover-fg, .ely-press-bg { transition: background .15s, color .15s; }
    .ely-hover-bg:hover { background: var(--ely-hover-bg) !important; }
    .ely-hover-fg:hover { color: var(--ely-hover-fg) !important; }
    .ely-press-bg:active { background: var(--ely-press-bg) !important; }
    .ely-svg { display: block; flex-shrink: 0; overflow: visible; }
    .ely-link { color: var(--ely-primary, #4f5b92); text-decoration: underline; text-underline-offset: 2px; cursor: pointer; }
    .ely-link.ely-link-views { display: inline-flex; flex-direction: column; color: inherit; text-decoration: none; }
    .ely-button { font: inherit; border: 0; border-radius: var(--ely-radius, 20px); padding: 10px 24px; background: var(--ely-primary, #4f5b92); color: var(--ely-on-primary, #fff); cursor: pointer; }
    .ely-button-views { text-align: start; }
    .ely-button:disabled { opacity: .38; cursor: default; }
    .ely-button, .ely-card { transition: filter .12s; }
    /* Lighter under the mouse, darker while pressed: unless the view gives its own colour for that. */
    .ely-button:not(:disabled):not(.ely-hover-bg):hover, .ely-card.ely-clickable:not(.ely-hover-bg):hover { filter: brightness(1.1); }
    /* The keyboard's focus: the theme's focus colour (else primary) and
       focusWidth, or a view's focusRing. Inside a view that clips (rounded
       corners, a card, a scrolling view) it's drawn inside, so it isn't cut. */
    :where(.ely-button, .ely-card.ely-clickable, .ely-link, .ely-textfield, .ely-sheet-handle, input, select, textarea, a, [tabindex]):focus-visible { outline: var(--ely-focus-width, 2px) solid var(--ely-focus, var(--ely-primary, #4f5b92)); outline-offset: 2px; }
    :where(.ely-clips, .ely-card, .ely-scrollview, .ely-sheet-body, .ely-sheet) :where(.ely-button, .ely-card.ely-clickable, .ely-link, .ely-textfield, .ely-sheet-handle, input, select, textarea, a, [tabindex]):focus-visible { outline-offset: calc(-1 * var(--ely-focus-width, 2px)); }
    .ely-ring-inside:focus-visible { outline-offset: calc(-1 * var(--ely-focus-width, 2px)) !important; }
    .ely-button:not(:disabled):not(.ely-press-bg):active, .ely-card.ely-clickable:not(.ely-press-bg):active { filter: brightness(.9); }
    .ely-card.ely-clickable { cursor: pointer; }
    .ely-in-fade { animation: ely-fade .25s ease-out; }
    .ely-in-slide { animation: ely-slide .3s cubic-bezier(.33, 1, .68, 1); }
    .ely-in-scale { animation: ely-scale .25s cubic-bezier(.34, 1.56, .64, 1); }
    @keyframes ely-fade { from { opacity: 0; } }
    @keyframes ely-slide { from { opacity: 0; transform: translateY(16px); } }
    @keyframes ely-scale { from { opacity: 0; transform: scale(.85); } }
    @media (prefers-reduced-motion: reduce) { .ely-in-fade, .ely-in-slide, .ely-in-scale { animation: none; } }
    .ely-textfield { font: inherit; padding: 14px 16px; border: 1px solid var(--ely-border, #77767a); border-radius: var(--ely-radius, 4px); min-width: 0; }
    .ely-checkbox, .ely-slider { accent-color: var(--ely-primary, auto); }
    .ely-checkbox, .ely-switch { display: flex; align-items: center; gap: 12px; padding: 8px 0; }
    /* A switch, as phones draw one: its label first, then a rounded track at
       the row's end (the theme's primary when on) whose knob slides across.
       The browser's own checkbox stays underneath, for keyboards and screen readers. */
    .ely-switch > input { order: 2; margin: 0 0 0 auto; appearance: none; -webkit-appearance: none; flex: none; position: relative; width: 44px; height: 26px; border-radius: 13px; background: var(--ely-border, #c4c2c9); cursor: pointer; transition: background-color .2s ease; }
    .ely-switch > input::before { content: ""; position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0,0,0,.3); transition: transform .2s cubic-bezier(.33, 1, .68, 1); }
    .ely-switch > input:checked { background: var(--ely-primary, #6750a4); }
    .ely-switch > input:checked::before { transform: translateX(18px); }
    .ely-switch > input:disabled { opacity: .5; cursor: default; }
    .ely-switch > input:focus-visible { outline: 2px solid var(--ely-focus, var(--ely-primary, #6750a4)); outline-offset: 2px; }
    @media (prefers-reduced-motion: reduce) { .ely-switch > input, .ely-switch > input::before { transition: none; } }
    .ely-picker { display: flex; flex-direction: column; gap: 6px; }
    .ely-picker > select { font: inherit; padding: 12px 14px; border: 1px solid var(--ely-border, #77767a); border-radius: var(--ely-radius, 4px); background: var(--ely-background, transparent); color: inherit; min-width: 0; }
    .ely-heading-holds { display: contents; }
    .ely-game { display: block; width: 100%; height: 300px; min-width: 0; touch-action: none; }
    .ely-game:focus:not(:focus-visible) { outline: none; }
    /* Stretched across a Row, or growing in a Column: as tall as the room it's given. */
    .ely-row[style*="align-items: stretch"] > .ely-game:not([style*="height:"]), .ely-column > .ely-game[style*="flex: "]:not([style*="height:"]) { height: auto; min-height: 0; align-self: stretch; }
    .ely-card { overflow: hidden; border-radius: var(--ely-radius, 12px); padding: 12px; background: var(--ely-surface, #f3f0f7); box-shadow: 0 1px 2px rgba(0,0,0,.2); }
    .ely-stack { display: grid; position: relative; justify-items: start; align-items: start; }
    .ely-stack > * { grid-area: 1 / 1; }
    /* (Each in its turn, pinned or not: a later view goes over an earlier one.) */
    :where(.ely-stack > *) { position: relative; }
    /* Pinned: as big as it needs (a Row too), unless it gives a width or both its sides. */
    .ely-stack > .ely-pinned { position: absolute; width: auto; }
    .ely-fill > * { flex-grow: 1; min-height: 0; }
    /* A Game pinned to two opposite edges fills between them (a canvas
       otherwise keeps its own size). */
    .ely-grid { display: grid; width: 100%; box-sizing: border-box; align-items: start; }
    /* Damn's dev tools (the dock, its steps, the inspector) share one
       quiet look, apart from any app's: dark, the system's own type, values
       in monospace. */
    .ely-dock, .ely-inspector { --ely-dt-bg: #18181b; --ely-dt-line: rgba(255,255,255,.09); --ely-dt-text: #f4f4f5; --ely-dt-dim: #a1a1aa; --ely-dt-hover: rgba(255,255,255,.08);
      background: var(--ely-dt-bg); color: var(--ely-dt-text); border: 1px solid var(--ely-dt-line); box-sizing: border-box;
      font: 500 12px/1.4 system-ui, -apple-system, "Segoe UI", sans-serif; letter-spacing: 0; text-align: left;
      box-shadow: 0 10px 30px rgba(0,0,0,.22), 0 2px 6px rgba(0,0,0,.18); -webkit-font-smoothing: antialiased; }
    .ely-dock { position: fixed; right: 16px; bottom: 16px; z-index: 2147483646; display: flex; align-items: center; gap: 2px;
      height: 36px; padding: 0 4px; border-radius: 10px; transition: right .18s ease; }
    .ely-dock.ely-dock-beside { right: calc(min(380px, 92vw) + 28px); }
    .ely-dock button { display: inline-flex; align-items: center; justify-content: center; gap: 6px; height: 28px; min-width: 28px; padding: 0 6px;
      border: 0; border-radius: 7px; background: none; color: inherit; font: inherit; cursor: pointer; }
    .ely-dock button:hover:not(:disabled) { background: var(--ely-dt-hover); }
    .ely-dock button:focus-visible, .ely-inspector button:focus-visible { outline: 2px solid #a78bfa; outline-offset: 1px; }
    .ely-dock button:disabled { color: #52525b; cursor: default; }
    .ely-dock-mark::before { content: ""; width: 10px; height: 10px; border-radius: 3px; transform: rotate(45deg);
      background: linear-gradient(135deg, #c4b5fd, #7c3aed); }
    .ely-dock-folded { gap: 0; }
    .ely-dock-folded > :not(.ely-dock-mark) { display: none !important; }
    .ely-timebar { display: flex; align-items: center; gap: 2px; padding-right: 4px; margin-right: 2px; border-right: 1px solid var(--ely-dt-line); }
    .ely-timebar[hidden] { display: none; }
    .ely-timebar-label { max-width: 260px; padding: 0 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--ely-dt-dim); }
    .ely-timebar-label b { color: var(--ely-dt-text); font-weight: 600; font-variant-numeric: tabular-nums; margin-right: 2px; }
    /* <debug> */
    .ely-inspect-button { padding: 0 10px 0 8px !important; }
    .ely-inspect-button.ely-inspect-open { background: var(--ely-dt-hover) !important; }
    .ely-inspector { position: fixed; top: 12px; right: 12px; bottom: 12px; width: min(380px, 92vw); z-index: 2147483647;
      display: flex; flex-direction: column; border-radius: 12px; overflow: hidden; }
    .ely-inspector[hidden] { display: none; }
    .ely-inspector-head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 12px 12px 10px; border-bottom: 1px solid var(--ely-dt-line); }
    .ely-inspector h2 { flex: 1; margin: 0; font-size: 13px; font-weight: 600; }
    .ely-inspector-fps { color: var(--ely-dt-dim); font-variant-numeric: tabular-nums; padding: 2px 6px; border-radius: 5px; background: var(--ely-dt-hover); }
    .ely-inspector-close { display: inline-flex; align-items: center; justify-content: center; width: 26px; height: 26px; border: 0; border-radius: 7px;
      background: none; color: var(--ely-dt-dim); cursor: pointer; }
    .ely-inspector-close:hover { background: var(--ely-dt-hover); color: var(--ely-dt-text); }
    .ely-inspector-filter { width: 100%; height: 30px; box-sizing: border-box; padding: 0 10px; border: 1px solid var(--ely-dt-line); border-radius: 7px;
      background: rgba(255,255,255,.04); color: var(--ely-dt-text); font: inherit; outline: none; }
    .ely-inspector-filter:focus { border-color: #a78bfa; }
    .ely-inspector-body { flex: 1; overflow: auto; padding: 4px 12px 16px; }
    .ely-inspector h3 { display: flex; align-items: center; gap: 6px; margin: 14px 0 6px; font-size: 11px; font-weight: 600; color: var(--ely-dt-dim);
      text-transform: uppercase; letter-spacing: .06em; }
    .ely-inspector .ely-count { padding: 0 6px; border-radius: 8px; background: #7f1d1d; color: #fecaca; letter-spacing: 0; }
    .ely-inspector .ely-comp { display: flex; align-items: center; gap: 6px; padding: 3px 0; font-weight: 600; }
    .ely-inspector .ely-comp::before { content: ""; width: 6px; height: 6px; border-radius: 2px; background: #a78bfa; }
    .ely-inspector .ely-rows { margin: 0 0 4px 3px; padding-left: 10px; border-left: 1px solid var(--ely-dt-line); }
    .ely-inspector .ely-row-kv, .ely-inspector .ely-row-kv summary { display: flex; gap: 10px; align-items: baseline; min-width: 0; padding: 2px 0;
      font: 12px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace; }
    .ely-inspector details.ely-row-kv { display: block; }
    .ely-inspector .ely-row-kv b { flex: none; font-weight: 500; color: #c4b5fd; }
    .ely-inspector .ely-row-kv span { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--ely-dt-text); }
    .ely-inspector .ely-row-kv small { flex: none; color: var(--ely-dt-dim); font: 11px system-ui, sans-serif; }
    .ely-inspector summary { cursor: pointer; list-style: none; }
    .ely-inspector summary::-webkit-details-marker { display: none; }
    .ely-inspector summary:hover span { text-decoration: underline dotted; }
    .ely-inspector pre { white-space: pre-wrap; word-break: break-word; margin: 4px 0 8px; padding: 8px; max-height: 50vh; overflow: auto;
      border-radius: 7px; background: rgba(255,255,255,.04); font: 12px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace; }
    .ely-inspector .ely-none { color: var(--ely-dt-dim); }
    .ely-inspector .ely-err { margin: 6px 0; padding: 8px 10px; border-radius: 7px; background: rgba(239,68,68,.12); color: #fecaca;
      font: 12px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace; }
    .ely-inspector .ely-err small { display: block; margin-top: 2px; color: #fca5a5; opacity: .8; }
    /* </debug> */
  `;

  // Show a component as the page.
  function mount(cls, where = document.getElementById("app") || document.body) {
    const style = document.createElement("style");
    style.textContent = STYLE;
    document.head.appendChild(style);
    // A view at the window's edge draws its focus ring inside itself, where
    // it can be seen (outside, it would be off the screen).
    document.addEventListener("focusin", (e) => {
      const el = e.target;
      if (!el || !el.classList || !el.getBoundingClientRect) return;
      const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
      const room = (parseFloat(cs.getPropertyValue("--ely-focus-width")) || 2) + 2;
      el.classList.toggle("ely-ring-inside", r.left < room || r.top < room || innerWidth - r.right < room || innerHeight - r.bottom < room);
    });
    host = where;
    // The first draw the build put in the page, while the code loaded: this
    // draw takes its place.
    host.textContent = "";
    for (const pre of document.head.querySelectorAll ? [...document.head.querySelectorAll("style[data-ely-pre]")] : []) pre.remove();
    host.classList.add("ely-app");
    // A timer's function may change state: draw again after it, as after an event.
    __ely.setRedraw(() => render());
    root = create(comp(cls, {}));
    host.appendChild(root.dom);
    // An address with a section (index.html#/pricing#plans): it shows there.
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(() => seekSection());
    // The window resized or the phone turned: draw again, once a frame, so
    // components that read screen.width() or screen.size() follow it.
    // Also when the keyboard comes up or a foldable folds.
    const sc = __ely.screen;
    const shape = () => JSON.stringify([sc.width(), sc.height(), sc.safeArea(), sc.keyboardHeight(), sc.fold(), sc.reducedMotion()]);
    let size = shape(), waiting = false;
    const changed = () => {
      if (waiting) return;
      waiting = true;
      requestAnimationFrame(() => {
        waiting = false;
        const now = shape();
        if (now === size) return;
        size = now;
        render();
      });
    };
    addEventListener("resize", changed);
    if (typeof matchMedia === "function") matchMedia("(prefers-reduced-motion: reduce)").addEventListener?.("change", changed);
    if (globalThis.visualViewport) visualViewport.addEventListener("resize", changed);
    if (globalThis.navigator && navigator.devicePosture) navigator.devicePosture.addEventListener("change", changed);
    bar.update();
    inspector.start();
    if (lazies.length) {
      const idle = globalThis.requestIdleCallback || ((f) => setTimeout(f, 300));
      idle(() => lazies.forEach((s) => s.load()));
    }
    // For the browser's console and for tests: `elysium.history.back()`.
    globalThis.elysium = { history, inspector };
  }

  return { Component, view, comp, change, mount, history, copy, lazy, theme };
})();
// ==== end of Damn UI runtime ====
