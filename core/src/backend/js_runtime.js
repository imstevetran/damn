// ==== Damn runtime for JavaScript (Node and browsers) ====
const __ely = (() => {
  const isNode = typeof process !== "undefined" && process.versions && process.versions.node;
  // DAMN_X settings (the language's name) are read as ELYSIUM_X (its name
  // until December 2026), so either works; one already set wins.
  if (isNode) for (const k of Object.keys(process.env)) if (k.startsWith("DAMN_") && process.env["ELYSIUM_" + k.slice(5)] === undefined) process.env["ELYSIUM_" + k.slice(5)] = process.env[k];
  // In a Cloudflare Worker (--target worker), Node's modules are those its
  // nodejs_compat has, through getBuiltinModule; one it hasn't is null.
  const nodeRequire = !isNode ? null
    : globalThis.__elyWorker ? (name) => { try { const get = globalThis.process.getBuiltinModule; return get ? get("node:" + name) ?? null : null; } catch (_) { return null; } }
    : (typeof require === "function" ? require : (globalThis.process.getBuiltinModule || (() => null)));
  const nodeFs = isNode ? nodeRequire("fs") : null;
  // A Cloudflare Worker (--target worker): its `main`, the handler
  // server.listen gave, and the env of the request being answered.
  let workerMain = null, workerStarted = null, workerServer = null, workerEnv = null;
  // Its scheduled functions, [schedule, function]: a cron trigger runs them.
  const workerJobs = [];
  // The async functions a request has running. Cloudflare drops what's still
  // going once the reply is sent, unless it's told (ctx.waitUntil), so each
  // async function says when it starts and ends, to the request it's in.
  const workerHere = globalThis.__elyWorker ? (() => { const m = nodeRequire("async_hooks"); return m ? new m.AsyncLocalStorage() : null; })() : null;
  let workerLast = null;
  function running() {
    const at = workerHere ? workerHere.getStore() : workerLast;
    if (!at) return () => {};
    at.running++;
    let over = false;
    return () => {
      if (over) return;
      over = true;
      if (--at.running === 0 && at.idle) { at.idle(); at.idle = null; }
    };
  }
  // Runs `f` for a request (or a trigger): what it leaves running finishes after it.
  function workerIn(ctx, f) {
    const at = { running: 0, idle: null };
    const go = async () => {
      try { return await f(); } finally {
        flush();
        if (at.running > 0 && ctx && ctx.waitUntil) ctx.waitUntil(new Promise((ok) => { at.idle = ok; }).then(flush));
      }
    };
    if (workerHere) return workerHere.run(at, go);
    workerLast = at;
    return go();
  }

  // ---------- output ----------
  let pending = "";
  function write(text) {
    if (nodeFs) {
      nodeFs.writeSync(1, text);
    } else {
      pending += text;
      const lines = pending.split("\n");
      pending = lines.pop();
      for (const l of lines) console.log(l);
    }
  }
  function writeErr(text) {
    if (nodeFs) nodeFs.writeSync(2, text);
    else console.error(text.replace(/\n$/, ""));
  }
  function flush() {
    if (!nodeFs && pending) { console.log(pending); pending = ""; }
  }

  // ---------- errors ----------
  // A panic is a bug found while running (a failed check, an index outside a
  // list, division by zero). `catch` doesn't catch it: the program stops.
  class Panic extends Error {}
  // A Damn `throw` of any value.
  class Thrown extends Error {
    constructor(value) { super(typeof value === "string" ? value : messageOf(value)); this.value = value; }
  }
  // `x?` on an `err` / `nil`: returns it from the enclosing function.
  class Propagate { constructor(result) { this.result = result; } }
  class ExpectFailed extends Error {}

  function panic(msg) { throw new Panic(String(msg)); }
  function isPanic(e) { return e instanceof Panic || e instanceof ExpectFailed || e instanceof RangeError && /call stack/.test(e.message); }

  function messageOf(v) {
    if (v && v.$exception) return v.message;
    if (v instanceof Error) return v.message;
    if (jsExtends(v, "JsError__")) return jsStr(v.message);
    return show(v);
  }

  // ---------- showing values ----------
  function showFloat(n) {
    if (Number.isFinite(n) && Number.isInteger(n)) return n.toFixed(1);
    return String(n);
  }
  // `shape` says where floats are: "f", [shape], {ok,err}, {t:[...]}, {r:{...}}.
  function show(v, shape, nested) {
    if (v === null || v === undefined) return "nil";
    if (typeof v === "number") return shape === "f" ? showFloat(v) : String(v);
    if (typeof v === "string") return nested ? JSON.stringify(v) : v;
    if (typeof v === "boolean") return String(v);
    if (typeof v === "function") return "<function>";
    if (Array.isArray(v)) {
      const inner = Array.isArray(shape) ? shape[0] : (shape && shape.t ? null : undefined);
      return "[" + v.map((x, i) => show(x, shape && shape.t ? shape.t[i] : inner, true)).join(", ") + "]";
    }
    if (v.$result) {
      return v.$result === "ok" ? "ok(" + show(v.value, shape && shape.ok, true) + ")" : "err(" + show(v.error, shape && shape.err, true) + ")";
    }
    if (v.$tag) {
      return v.$v.length ? v.$tag + "(" + v.$v.map((x) => show(x, undefined, true)).join(", ") + ")" : v.$tag;
    }
    if (v.$exception) return "Exception: " + v.message;
    if (v instanceof Set) return "{" + [...v].map((x) => show(x, undefined, true)).join(", ") + "}";
    if (v instanceof Map) return "{" + [...v].map(([k, x]) => show(k, undefined, true) + ": " + show(x, undefined, true)).join(", ") + "}";
    if (v.$unique) return "unique(" + (v.description ?? "") + ")";
    const keys = Object.keys(v);
    const fields = keys.map((k) => k + ": " + show(v[k], shape && shape.r ? shape.r[k] : undefined, true)).join(", ");
    const ctor = v.constructor && v.constructor !== Object ? v.constructor.name : "";
    if (ctor) return ctor + "(" + fields + ")";
    // Records print like JSON, as on the native target.
    return "{" + keys.map((k) => JSON.stringify(k) + ": " + show(v[k], shape && shape.r ? shape.r[k] : undefined, true)).join(", ") + "}";
  }

  // `print` writes one line; `console.write` writes without the line break.
  function print(...args) { write(args.map((a) => show(a)).join("") + "\n"); }
  function writeOut(...args) { write(args.map((a) => show(a)).join("")); }

  // ---------- whole numbers ----------
  // Whole numbers are exact up to 2^53 on this target; past that is a panic
  // rather than a silently wrong answer.
  // The message names the sum, as natively and on Dart (where the limit is 2^63).
  function checkInt(n, a, op, b) {
    if (!Number.isSafeInteger(n)) panic("whole number too big: " + a + " " + op + " " + b);
    return n;
  }
  const iadd = (a, b) => checkInt(a + b, a, "+", b);
  const isub = (a, b) => checkInt(a - b, a, "-", b);
  const imul = (a, b) => checkInt(a * b, a, "*", b);
  function idiv(a, b) { if (b === 0) panic("division by zero"); return Math.trunc(a / b); }
  function imod(a, b) { if (b === 0) panic("division by zero"); return a % b; }
  function div(a, b) {
    if (Number.isInteger(a) && Number.isInteger(b)) return idiv(a, b);
    return a / b;
  }
  function mod(a, b) {
    if (Number.isInteger(a) && Number.isInteger(b)) return imod(a, b);
    return a % b;
  }
  function add(a, b, sa, sb) {
    if (typeof a === "string" || typeof b === "string") {
      return (typeof a === "string" ? a : show(a, sa)) + (typeof b === "string" ? b : show(b, sb));
    }
    if (Array.isArray(a) && Array.isArray(b)) return a.concat(b);
    return a + b;
  }

  // ---------- equality and types ----------
  function eq(a, b) {
    if (a === b) return true;
    if (a === null || b === null || a === undefined || b === undefined) return a == b;
    if (typeof a !== "object" || typeof b !== "object") return false;
    if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((x, i) => eq(x, b[i]));
    if (a.$unique || b.$unique) return false;
    const ka = Object.keys(a), kb = Object.keys(b);
    return ka.length === kb.length && ka.every((k) => eq(a[k], b[k]));
  }
  function typeName(v) {
    if (v === null || v === undefined) return "Nil";
    if (typeof v === "number") return Number.isInteger(v) ? "Int" : "Float";
    if (typeof v === "string") return "String";
    if (typeof v === "boolean") return "Bool";
    if (typeof v === "function") return "Function";
    if (Array.isArray(v)) return "Array";
    if (v.$result) return "Result";
    if (v.$enum) return v.$enum;
    if (v.$exception) return "exception";
    if (v.constructor && v.constructor !== Object) return v.constructor.name;
    return "Record";
  }
  function is(v, t) {
    switch (t) {
      case "Int": return Number.isInteger(v);
      case "Float": return typeof v === "number";
      case "Number": return typeof v === "number";
      case "String": return typeof v === "string";
      case "Bool": return typeof v === "boolean";
      case "Nil": return v === null || v === undefined;
      case "Array": return Array.isArray(v);
      case "Function": return typeof v === "function";
      case "Record": case "Object": return v !== null && typeof v === "object" && !Array.isArray(v);
      case "exception": case "Exception": return !!(v && v.$exception) || v instanceof Error;
    }
    if (v === null || v === undefined || typeof v !== "object") return false;
    if (v.$enum === t || v.$tag === t) return true;
    for (let p = Object.getPrototypeOf(v); p; p = Object.getPrototypeOf(p)) {
      if (p.constructor && p.constructor.name === t) return true;
    }
    return false;
  }

  // ---------- collections ----------
  function length(x) {
    if (x === null || x === undefined) panic("can't take the length of nil");
    if (typeof x === "string" || Array.isArray(x)) return x.length;
    if (x instanceof Set || x instanceof Map) return x.size;
    return Object.keys(x).length;
  }
  function at(t, i) {
    if (t === null || t === undefined) panic("can't read [" + show(i, undefined, true) + "] of nil");
    if (Array.isArray(t) || typeof t === "string") {
      // (A name, which a list or text hasn't: nil, as for a key a record
      // hasn't; its own methods by name, as `js.get` gives them.)
      if (typeof i === "string") {
        const v = t[i];
        if (typeof v === "function" && !Object.prototype.hasOwnProperty.call(t, i)) return (...args) => v.apply(t, args) ?? null;
        return v ?? null;
      }
      if (!Number.isInteger(i)) panic("a position must be a whole number, not " + show(i, undefined, true));
      if (i < 0 || i >= t.length) panic("position " + i + " is outside the " + (typeof t === "string" ? "text" : "list") + " (it has " + t.length + (typeof t === "string" ? " characters)" : " items)"));
      return t[i];
    }
    if (t instanceof Map) return t.has(i) ? t.get(i) : null;
    const v = t[i];
    // (Only a record's own keys, as in `member`.)
    if ((typeof v === "function" || i === "__proto__") && Object.getPrototypeOf(t) === Object.prototype && !Object.prototype.hasOwnProperty.call(t, i)) return null;
    return v === undefined ? null : v;
  }
  // One record's keys put into another, `__proto__` as a key like the others.
  function putKeys(to, from) {
    if (!Object.prototype.hasOwnProperty.call(from, "__proto__")) return Object.assign(to, from);
    for (const k of Object.keys(from)) setAt(to, k, from[k]);
    return to;
  }
  // A list's item where the checker knows it's a list: small enough for
  // the engine to inline, and the full checks (and their messages) only
  // when the position is outside it (no item of a list is undefined).
  function ati(t, i) {
    const v = t[i];
    return v === undefined ? at(t, i) : v;
  }
  function setAti(t, i, v) {
    if (i >= 0 && i < t.length && Number.isInteger(i)) {
      t[i] = v;
      return v;
    }
    return setAt(t, i, v);
  }
  function setAt(t, i, v) {
    if (t === null || t === undefined) panic("can't set [" + show(i, undefined, true) + "] of nil");
    if (Array.isArray(t)) {
      if (!Number.isInteger(i) || i < 0 || i >= t.length) panic("position " + i + " is outside the list (it has " + t.length + " items)");
    }
    if (t instanceof Map) t.set(i, v);
    // (`t.__proto__ = v` would change what every other key gives.)
    else if (i === "__proto__") Object.defineProperty(t, i, { value: v, writable: true, enumerable: true, configurable: true });
    else t[i] = v;
    return v;
  }
  function member(t, f) {
    if (t === null || t === undefined) panic("can't read `" + f + "` of nil");
    // A record has only its own fields: `constructor`, `toString` or
    // `__proto__` it doesn't have is nil (as on the other targets), not
    // JavaScript's, so names from a request can't reach the prototype.
    if (typeof t === "object" && Object.getPrototypeOf(t) === Object.prototype && !Object.prototype.hasOwnProperty.call(t, f)) {
      // (`heap.size`, a getter of a ported package's class.)
      const get = typeof t.__class === "string" ? jsClassMethod(t, "__get_" + f) : undefined;
      return get === undefined ? null : get(t) ?? null;
    }
    const v = t[f];
    if (typeof v === "function" && !Object.prototype.hasOwnProperty.call(t, f)) return v.bind(t);
    return v === undefined ? null : v;
  }
  function range(a, b, inclusive) {
    const out = [];
    for (let i = a; inclusive ? i <= b : i < b; i++) out.push(i);
    return out;
  }
  function iter(x) {
    if (x === null || x === undefined) panic("can't loop over nil");
    if (Array.isArray(x) || typeof x === "string") return x;
    if (x instanceof Set) return [...x];
    if (x instanceof Map) return [...x.keys()];
    if (typeof x === "number") return range(0, x, false);
    return Object.keys(x);
  }
  // The items there when a loop starts, whatever its body does to the list.
  function iterCopy(x) { return Array.isArray(x) ? x.slice() : iter(x); }
  function enumerate(x) { return [...iter(x)].map((v, i) => [i, v]); }
  function destruct(v, i, name) {
    if (Array.isArray(v)) return at(v, i);
    return member(v, name);
  }

  // Methods on built-in values: "abc".length(), list.push(4), ...
  const stringMethods = {
    length: (s) => s.length,
    isEmpty: (s) => s.length === 0,
    startsWith: (s, p) => s.startsWith(p),
    endsWith: (s, p) => s.endsWith(p),
    contains: (s, p) => s.includes(p),
    includes: (s, p) => s.includes(p),
    toUpper: (s) => s.toUpperCase(),
    toLower: (s) => s.toLowerCase(),
    toUpperCase: (s) => s.toUpperCase(),
    toLowerCase: (s) => s.toLowerCase(),
    trim: (s) => s.trim(),
    trimStart: (s) => s.trimStart(),
    trimEnd: (s) => s.trimEnd(),
    charAt: (s, i) => s.charAt(i),
    charCodeAt: (s, i) => s.charCodeAt(i),
    indexOf: (s, p) => s.indexOf(p),
    lastIndexOf: (s, p) => s.lastIndexOf(p),
    slice: (s, a, b) => s.slice(a, b),
    substring: (s, a, b) => s.substring(a, b),
    replace: (s, a, b) => s.split(a).join(b),
    replaceAll: (s, a, b) => s.split(a).join(b),
    split: (s, sep) => s.split(sep),
    padStart: (s, n, c) => s.padStart(n, c),
    padEnd: (s, n, c) => s.padEnd(n, c),
    repeat: (s, n) => s.repeat(n),
    concat: (s, ...xs) => s.concat(...xs),
    search: (s, p) => s.search(p),
    match: (s, p) => s.match(p),
    toString: (s) => s,
    toInt: (s) => toInt(s),
    toFloat: (s) => toFloat(s),
  };
  const arrayMethods = {
    length: (a) => a.length,
    count: (a) => a.length,
    isEmpty: (a) => a.length === 0,
    push: (a, ...xs) => { a.push(...xs); return null; },
    append: (a, ...xs) => { a.push(...xs); return null; },
    pop: (a) => (a.length ? a.pop() : null),
    first: (a) => (a.length ? a[0] : null),
    last: (a) => (a.length ? a[a.length - 1] : null),
    contains: (a, x) => a.some((y) => eq(x, y)),
    includes: (a, x) => a.some((y) => eq(x, y)),
    indexOf: (a, x) => a.findIndex((y) => eq(x, y)),
    map: (a, f) => a.map((x) => f(x)),
    filter: (a, f) => a.filter((x) => f(x)),
    reduce: (a, f, init) => a.reduce((acc, x) => f(acc, x), init),
    forEach: (a, f) => { a.forEach((x) => f(x)); return null; },
    find: (a, f) => { const r = a.find((x) => f(x)); return r === undefined ? null : r; },
    any: (a, f) => a.some((x) => f(x)),
    all: (a, f) => a.every((x) => f(x)),
    join: (a, sep) => a.map((x) => show(x)).join(sep ?? ","),
    reversed: (a) => [...a].reverse(),
    reverse: (a) => a.reverse(),
    sorted: (a, f) => [...a].sort(f ? (x, y) => f(x, y) : (x, y) => (x < y ? -1 : x > y ? 1 : 0)),
    sort: (a, f) => a.sort(f ? (x, y) => f(x, y) : (x, y) => (x < y ? -1 : x > y ? 1 : 0)),
    slice: (a, s, e) => a.slice(s, e),
    concat: (a, ...xs) => a.concat(...xs),
    repeat: (a, n) => {
      if (a.length === 1) return n > 0 ? new Array(n).fill(a[0]) : [];
      const out = [];
      for (let i = 0; i < n; i++) for (const x of a) out.push(x);
      return out;
    },
    insert: (a, i, x) => { a.splice(i, 0, x); return null; },
    remove: (a, i) => at(a, i) && a.splice(i, 1)[0],
    toString: (a) => show(a),
  };
  // A decimal as a whole number: it has to be one that fits.
  function whole(x) {
    if (!Number.isFinite(x) || Math.abs(x) >= 9.223372036854775e18) panic("can't make a whole number of " + show(x));
    return x === 0 ? 0 : x;
  }
  // Methods on numbers (one kind in JavaScript: the checker knows which).
  const numberMethods = {
    toFloat: (n) => n,
    abs: (n) => Math.abs(n),
    toInt: (x) => whole(Math.trunc(x)),
    // Halves away from zero, as on the other targets.
    round: (x) => whole(Math.sign(x) * Math.round(Math.abs(x))),
    floor: (x) => whole(Math.floor(x)),
    ceil: (x) => whole(Math.ceil(x)),
    isNaN: (x) => Number.isNaN(x),
    min: (a, b) => (b < a ? b : a),
    max: (a, b) => (b > a ? b : a),
  };
  function method(o, name, ...args) {
    if (o === null || o === undefined) panic("can't call `" + name + "` on nil");
    if (typeof o === "number" && Object.hasOwn(numberMethods, name)) return numberMethods[name](o, ...args);
    if (typeof o === "string" && stringMethods[name]) return stringMethods[name](o, ...args);
    if (Array.isArray(o) && arrayMethods[name]) return arrayMethods[name](o, ...args);
    const f = o[name];
    // (A record has only its own, not JavaScript's `valueOf`.)
    if (typeof f === "function" && (typeof o !== "object" || Object.getPrototypeOf(o) !== Object.prototype || Object.prototype.hasOwnProperty.call(o, name))) {
      const r = f.apply(o, args);
      return r === undefined ? null : r;
    }
    // A method of its class, of an object a ported package made.
    const m = jsClassMethod(o, name);
    if (m !== undefined) return m(o, ...args) ?? null;
    if (name === "toString") return show(o);
    if (name === "length" || name === "count") return length(o);
    panic("a " + typeName(o) + " has no `" + name + "`");
  }

  // ---------- Result and Option ----------
  const ok = (value) => ({ $result: "ok", value: value === undefined ? null : value });
  const err = (error) => ({ $result: "err", error: error === undefined ? null : error });
  const isOk = (r) => r !== null && typeof r === "object" && r.$result === "ok";
  const isErr = (r) => r !== null && typeof r === "object" && r.$result === "err";
  function propagate(r) {
    if (r === null || r === undefined) throw new Propagate(null);
    if (isErr(r)) throw new Propagate(r);
    if (isOk(r)) return r.value;
    return r;
  }

  // ---------- exceptions ----------
  function createException(message) {
    const stack = new Error().stack.split("\n").slice(3).map((l) => l.trim()).join("\n");
    return { $exception: true, message: String(message ?? ""), stack };
  }
  function toThrow(v) { return v instanceof Error ? v : new Thrown(v); }
  function caught(e) {
    if (e instanceof Thrown) return e.value;
    if (e instanceof Error) return { $exception: true, message: e.message, stack: e.stack || "" };
    return e;
  }
  function checkFailed(message) { panic("check failed: " + message); }
  function noMatch(v) { panic("no case matched " + show(v, undefined, true)); }

  // ---------- tests ----------
  function expect(cond) { if (cond !== true) throw new ExpectFailed("expected true, got " + show(cond, undefined, true)); }
  function todo(msg) { writeErr("TODO" + (msg ? ": " + msg : "") + "\n"); }
  function question(msg) { writeErr("QUESTION" + (msg ? ": " + msg : "") + "\n"); }
  function runSpecs(specs) {
    if (asTask()) return;
    let passed = 0, failed = 0;
    const steps = [];
    for (const [name, feats] of specs) {
      steps.push([name, null]);
      for (const f of feats) steps.push([name, f]);
    }
    // In order; a test that awaits gives a promise, and the next one starts
    // when it has settled.
    const from = (i) => {
      for (; i < steps.length; i++) {
        const [name, f] = steps[i];
        if (!f) { write(name + "\n"); continue; }
        const [feat, body] = f;
        const ok = () => { passed++; write("  ✓ " + feat + "\n"); };
        const bad = (e) => { failed++; write("  ✗ " + feat + ": " + (e instanceof Thrown ? "threw " + messageOf(e.value) : e.message) + "\n"); };
        let got;
        try { got = body(); } catch (e) { bad(e); continue; }
        if (got != null && typeof got.then === "function") {
          const at = i;
          got.then(ok, bad).then(() => from(at + 1));
          return;
        }
        ok();
      }
      write(passed + " passed, " + failed + " failed\n");
      flush();
      if (isNode && failed > 0) process.exitCode = 1;
    };
    from(0);
  }

  // ---------- time ----------
  function sleep(ms) {
    if (typeof SharedArrayBuffer !== "undefined" && typeof Atomics !== "undefined" && isNode) {
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
    } else {
      const end = Date.now() + ms;
      while (Date.now() < end) { /* browsers' main thread can't block */ }
    }
  }
  const sleepAsync = (ms) => new Promise((r) => setTimeout(r, ms));
  // An async function going on after an await (an answer came, a wait
  // ended): once the code that runs then has finished, the app draws what
  // it changed, as after an event or a timer. Several resumes, one draw.
  let redrawSoon = false;
  const resumed = (v) => {
    if (!redrawSoon && typeof uiRedraw === "function") {
      redrawSoon = true;
      setTimeout(() => { redrawSoon = false; if (uiRedraw) uiRedraw(); }, 0);
    }
    return v;
  };
  const now = () => (typeof performance !== "undefined" ? performance.now() : Date.now());
  function benchStart() { return now(); }
  function benchEnd(t) { write("bench: " + ((now() - t) / 1000).toFixed(6) + " s\n"); }

  function intervalMs(spec) {
    const s = spec.trim().toLowerCase();
    const units = { second: 1e3, seconds: 1e3, minute: 6e4, minutes: 6e4, hour: 36e5, hours: 36e5, day: 864e5, days: 864e5, week: 6048e5, weeks: 6048e5 };
    let m = s.match(/^every\s+(\d+)?\s*(second|seconds|minute|minutes|hour|hours|day|days|week|weeks)$/);
    if (m) return (m[1] ? Number(m[1]) : 1) * units[m[2]];
    const aliases = { minutely: 6e4, hourly: 36e5, daily: 864e5, weekly: 6048e5, monthly: 2592e6, "every month": 2592e6 };
    if (aliases[s]) return aliases[s];
    m = s.match(/^\*\/(\d+) \* \* \* \*$/);
    if (m) return Number(m[1]) * 6e4;
    if (s === "* * * * *") return 6e4;
    m = s.match(/^0 \*\/(\d+) \* \* \*$/);
    if (m) return Number(m[1]) * 36e5;
    return 864e5; // time-of-day and weekday schedules: check daily
  }
  const intervalKnown = (spec) => {
    const s = spec.trim().toLowerCase();
    return /^every\s+(\d+)?\s*(second|seconds|minute|minutes|hour|hours|day|days|week|weeks)$/.test(s) ||
      ["minutely", "hourly", "daily", "weekly", "monthly", "every month"].includes(s);
  };
  const DAYS = { sunday: 0, monday: 1, tuesday: 2, wednesday: 3, thursday: 4, friday: 5, saturday: 6 };
  // A clock schedule as cron ("m h dom mon dow"), or null for an interval.
  function cronOf(spec) {
    let s = spec.trim().toLowerCase().replace(/\s+/g, " ");
    // "at 17:30", "at 08:00 every day", "at 10:30 on monday": the time first.
    const at = s.match(/^at (\d{1,2}(?::\d{2})? ?(?:am|pm)?)(?: (?:every|on) (.+))?$/);
    if (at) s = (at[2] ? at[2] : "daily") + " at " + at[1];
    // "every monday": at midnight.
    if (/^(?:every )?(sunday|monday|tuesday|wednesday|thursday|friday|saturday|weekday|weekend)s?$/.test(s)) s += " at 0:00";
    if (/^\S+ \S+ \S+ \S+ \S+$/.test(s) && /^[\d*,\/-]+$/.test(s.replace(/ /g, ""))) return s;
    const m = s.match(/^(?:every )?(day|daily|weekday|weekdays|weekend|weekends|sunday|monday|tuesday|wednesday|thursday|friday|saturday)s? at (\d{1,2})(?::(\d{2}))? ?(am|pm)?$/);
    if (!m) return null;
    let h = Number(m[2]);
    const min = m[3] ? Number(m[3]) : 0;
    if (m[4] === "pm" && h < 12) h += 12;
    if (m[4] === "am" && h === 12) h = 0;
    if (h > 23 || min > 59) return null;
    const d = m[1];
    const dow = d === "day" || d === "daily" ? "*" : d.startsWith("weekday") ? "1-5" : d.startsWith("weekend") ? "0,6" : String(DAYS[d]);
    return `${min} ${h} * * ${dow}`;
  }
  // Which values a cron field allows, from lo to hi.
  function field(f, lo, hi) {
    const ok = new Set();
    for (const part of f.split(",")) {
      const [range, stepText] = part.split("/");
      const step = stepText ? Number(stepText) : 1;
      let a = lo, b = hi;
      if (range !== "*") {
        const [x, y] = range.split("-").map(Number);
        a = x; b = y === undefined ? (stepText ? hi : x) : y;
      }
      if (!(step > 0) || Number.isNaN(a) || Number.isNaN(b)) return null;
      for (let v = a; v <= b; v += step) if (v >= lo && v <= hi) ok.add(v);
    }
    return ok;
  }
  // The first minute after `from` (seconds) the schedule runs, in local time; null if none within a year.
  function nextRun(spec, from) {
    const cron = cronOf(spec);
    if (cron === null) return null;
    const [mi, ho, dm, mo, dw] = cron.split(" ");
    const M = field(mi, 0, 59), H = field(ho, 0, 23), D = field(dm, 1, 31), Mo = field(mo, 1, 12), W = field(dw, 0, 7);
    if (!M || !H || !D || !Mo || !W) return null;
    if (W.has(7)) W.add(0);
    const anyDay = dm === "*", anyWeek = dw === "*";
    let t = Math.floor(from / 60) * 60 + 60;
    for (let i = 0; i < 527040; i++, t += 60) {
      const d = new Date(t * 1000);
      const dayOk = anyDay && anyWeek ? true : anyDay ? W.has(d.getDay()) : anyWeek ? D.has(d.getDate()) : D.has(d.getDate()) || W.has(d.getDay());
      if (Mo.has(d.getMonth() + 1) && dayOk && H.has(d.getHours()) && M.has(d.getMinutes())) return t;
    }
    return null;
  }
  // Scheduled functions run in the background; like the native target, they
  // don't keep the program alive once `main` is done. A clock schedule
  // ("daily at 08:00", cron) waits for its next time, then the one after.
  function schedule(spec, fn) {
    if (globalThis.__elyWorker) { workerJobs.push([spec, fn]); return; }
    const run = () => { try { fn(); } catch (e) { report(e); } };
    if (cronOf(spec) === null) {
      const t = setInterval(run, intervalMs(spec));
      if (t && t.unref) t.unref();
      return;
    }
    const wait = () => {
      const next = nextRun(spec, Math.floor(Date.now() / 1000));
      if (next === null) return;
      // Timers wait at most about 24.8 days: a later time waits again.
      const ms = Math.min(next * 1000 - Date.now(), 2 ** 31 - 1);
      const t = setTimeout(() => { if (Date.now() >= next * 1000 - 50) run(); wait(); }, Math.max(0, ms));
      if (t && t.unref) t.unref();
    };
    wait();
  }

  // ---------- conversions ----------
  function toInt(v) {
    if (typeof v === "number") return Math.trunc(v);
    // (The whole text, or nil: "12abc" and "1.5" aren't whole numbers.)
    const t = String(v).trim();
    return /^[+-]?\d+$/.test(t) ? Number(t) + 0 : null;
  }
  function toFloat(v) {
    if (typeof v === "number") return Number.isNaN(v) ? null : v;
    const t = String(v).trim();
    return /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(t) ? Number(t) : null;
  }
  const str = (v) => show(v);

  // ---------- running ----------
  // app.onError: the functions told of each error nothing caught, as
  // {type, message, file, line} (file and line nil where they aren't known).
  const errorHandlers = [];
  const toldErrors = new WeakSet();
  let inErrorHandler = false;
  function tellError(e) {
    if (!errorHandlers.length || inErrorHandler) return;
    if (e && typeof e === "object") { if (toldErrors.has(e)) return; toldErrors.add(e); }
    const record = errorRecord(e);
    // A debug page finds its line in the source map, which takes a moment.
    if (record.file == null && hooks.place && e && e.stack) {
      hooks.place(String(e.stack)).then((at) => {
        const m = /^(.+):(\d+)$/.exec(at);
        if (m) { record.file = m[1].split(/[\\/]/).pop(); record.line = Number(m[2]); }
        tellRecord(record);
      });
      return;
    }
    tellRecord(record);
  }
  // What the page's own tools (js_ui.js, in a debug build) lend to these.
  const hooks = { place: null };
  function tellRecord(record) {
    inErrorHandler = true;
    try {
      for (const f of errorHandlers) {
        try { f(record); } catch (err) { writeErr("error in app.onError: " + (err && err.message ? err.message : String(err)) + "\n"); }
      }
    } finally { inErrorHandler = false; }
    // A handler may change what an app shows (a message, an error screen).
    resumed();
  }
  // An error as the program is told of it.
  function errorRecord(e) {
    const type = e instanceof Thrown ? "thrown" : "panic";
    const message = e instanceof Thrown ? messageOf(e.value) : e instanceof Panic ? e.message : e && e.message ? e.message : String(e);
    let file = null, line = null;
    const at = where(e);
    const m = at && /\(([^():]+):(\d+)\)/.exec(at);
    if (m) { file = m[1].split(/[\\/]/).pop(); line = Number(m[2]); }
    return { type, message, file, line };
  }
  // On a page, an error nothing in the program caught (in a click, a timer, a
  // promise) reaches the window: it's told too, once.
  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    window.addEventListener("error", (ev) => tellError(ev.error || new Error(ev.message)));
    window.addEventListener("unhandledrejection", (ev) => tellError(ev.reason instanceof Error ? ev.reason : new Error(String(ev.reason))));
  }
  // In a Worker, the same: an async function nothing waited for that failed.
  if (globalThis.__elyWorker && typeof addEventListener === "function") {
    addEventListener("unhandledrejection", (ev) => { if (ev.preventDefault) ev.preventDefault(); report(ev.reason); flush(); });
  }
  const app = {
    onError: (f) => { errorHandlers.push(f); return null; },
  };
  function report(e) {
    flush();
    if (e instanceof Panic) writeErr("error: " + e.message + "\n");
    else if (e instanceof Thrown) writeErr("Uncaught: " + messageOf(e.value) + "\n");
    else if (e instanceof RangeError && /call stack/.test(e.message)) writeErr("error: too many nested calls (stack overflow)\n");
    else writeErr("Uncaught: " + (e && e.message ? e.message : String(e)) + "\n");
    const at = where(e);
    if (at) writeErr(at);
    // A browser maps its own console's stack (not e.stack): show it there.
    else if (!isNode && e && e.stack) {
      console.error(e);
      if (hooks.place) hooks.place(String(e.stack)).then((found) => { if (found) writeErr("  at " + found + "\n"); });
    }
    if (isNode) process.exitCode = 1;
    tellError(e);
  }
  // The Damn lines an error went through, from its stack once a source
  // map has put the .dn lines in it (Node with --enable-source-maps).
  function where(e) {
    const stack = e && typeof e.stack === "string" ? e.stack : "";
    const here = isNode ? process.cwd() + require_sep() : "";
    const lines = [];
    for (const l of stack.split("\n")) {
      const m = /^\s*at (?:(?:async )?([^\s(]+) )?\(?(?:file:\/\/)?(.+?\.(?:dnx?|elyx?)):(\d+):\d+\)?$/.exec(l);
      if (!m) continue;
      let file = m[2];
      if (here && file.startsWith(here)) file = file.slice(here.length);
      const fn = (m[1] || "").replace(/^Object\./, "").replace(/\$$/, "");
      if (!fn || fn === "<anonymous>") continue; // the program's own start-up
      lines.push("  at " + fn + " (" + file + ":" + m[3] + ")\n");
      if (lines.length === 8) break;
    }
    return lines.join("");
  }
  function require_sep() { return isNode && process.platform === "win32" ? "\\" : "/"; }
  // ---------- background tasks (decision 29) ----------
  // `spawn work(a, b)` loads this same program again in a Web Worker (a
  // worker thread under Node), sets up its top-level values there and calls
  // `work` with copies of the arguments; only plain data goes in and out.
  const taskFns = {};
  const tasks = (table) => { Object.assign(taskFns, table); return null; };
  const nodeThreads = isNode ? nodeRequire("worker_threads") : null;
  // Is this copy of the program a task? Its top-level setup then starts no
  // tasks of its own (or every task would start another): their Task
  // never finishes.
  const inTask = !!((nodeThreads && !nodeThreads.isMainThread && nodeThreads.workerData && nodeThreads.workerData.elysiumTask) ||
    (typeof WorkerGlobalScope !== "undefined" && typeof self !== "undefined" && self instanceof WorkerGlobalScope && !self.elysiumMain));
  let settingUp = inTask;
  let taskScript = null;
  if (typeof document !== "undefined") {
    const s = document.querySelector('script[type="module"][src]');
    // (A page with no address of its own, such as the playground's frame,
    // has no script to start tasks from.)
    try { taskScript = new URL(s ? s.getAttribute("src") : "./app.js", location.href).href; } catch { taskScript = null; }
  } else if (isNode && nodeThreads && nodeThreads.isMainThread) {
    taskScript = process.argv[1];
  }
  function notPlain(v) {
    if (v === null || v === undefined) return null;
    const t = typeof v;
    if (t === "number" || t === "string" || t === "boolean") return null;
    if (Array.isArray(v) || v instanceof Set) {
      for (const x of v) { const bad = notPlain(x); if (bad) return bad; }
      return null;
    }
    if (t === "object" && Object.getPrototypeOf(v) === Object.prototype && !v.$result && !v.$enum && !v.$exception) {
      for (const k of Object.keys(v)) { const bad = notPlain(v[k]); if (bad) return bad; }
      return null;
    }
    return typeName(v);
  }
  const plainOnly = (v) => {
    const bad = notPlain(v);
    if (bad) panic("a background task takes and gives plain data (numbers, strings, lists, records), not a " + bad);
  };
  const messageOnly = (v) => {
    const bad = notPlain(v);
    if (bad) panic("a message to or from a background task is plain data (numbers, strings, lists, records), not a " + bad);
  };
  // In a task: `parent.send(x)` and `parent.tryReceive()`, to and from the
  // program that started it.
  const parentQueue = [];
  let parentPost = null;
  let parentPoll = () => {};
  const parent = {
    send: (v) => {
      if (!parentPost) panic("`parent` is for a background task, to talk to the program that started it");
      messageOnly(v);
      parentPost({ message: v === undefined ? null : v });
      return null;
    },
    tryReceive: () => {
      if (!parentPost) panic("`parent` is for a background task, to talk to the program that started it");
      parentPoll();
      return parentQueue.length ? parentQueue.shift() : null;
    },
  };
  function errorText(e) {
    if (e instanceof Panic) return e.message;
    if (e instanceof Thrown) return messageOf(e.value);
    return e && e.message ? e.message : String(e);
  }
  // In the task: set up, run, say how it went.
  async function runTask(name, args) {
    try {
      if (taskFns.__init) taskFns.__init();
      settingUp = false;
      const f = taskFns[name];
      if (!f) panic("no background function `" + name + "`");
      const v = await f(...args);
      plainOnly(v);
      flush();
      return { value: v === undefined ? null : v };
    } catch (e) {
      flush();
      return { error: errorText(e) };
    }
  }
  function spawn(name, args) {
    args.forEach(plainOnly);
    if (settingUp) {
      return { done: () => false, result: () => panic("the task isn't finished yet: check `done()` before `result()`") };
    }
    let outcome = null;
    let poll = () => {};
    let post = () => {};
    // Messages from the task (`parent.send(x)`), oldest first.
    const inbox = [];
    const arrived = (m) => {
      if (m && "message" in m) inbox.push(m.message);
      else outcome = m;
    };
    if (isNode && nodeThreads && taskScript) {
      const { port1, port2 } = new nodeThreads.MessageChannel();
      const w = new nodeThreads.Worker(taskScript, { workerData: { elysiumTask: true, name, args, port: port2 }, transferList: [port2] });
      w.unref();
      // A program that waits in a loop never gives the event loop a turn:
      // take the answers straight off the port.
      poll = () => {
        let m;
        while (!outcome && (m = nodeThreads.receiveMessageOnPort(port1))) arrived(m.message);
        if (outcome) port1.close();
      };
      post = (v) => { if (!outcome) port1.postMessage({ message: v }); };
    } else if (typeof Worker !== "undefined" && taskScript) {
      const w = new Worker(taskScript, { type: "module" });
      w.onmessage = (e) => { arrived(e.data); if (outcome) w.terminate(); };
      w.onerror = (e) => { outcome = { error: e.message || "it crashed" }; w.terminate(); };
      w.postMessage({ elysiumTask: true, name, args });
      post = (v) => { if (!outcome) w.postMessage({ message: v }); };
    } else {
      panic("background tasks need a browser with Web Workers or Node");
    }
    return {
      // `job.send(x)`: a copy of x for the task's `parent.tryReceive()`.
      send: (v) => { messageOnly(v); post(structuredClone(v)); return null; },
      // `job.tryReceive()`: the task's next `parent.send(x)`, or nil.
      tryReceive: () => { poll(); return inbox.length ? inbox.shift() : null; },
      done: () => { if (!outcome) poll(); return outcome !== null; },
      result: () => {
        if (!outcome) poll();
        if (!outcome) panic("the task isn't finished yet: check `done()` before `result()`");
        if ("error" in outcome) panic("the background task stopped: " + outcome.error);
        return structuredClone(outcome.value);
      },
    };
  }
  // Is this copy of the program a task? Then it answers instead of running main.
  function asTask() {
    if (!inTask) return false;
    if (nodeThreads && !nodeThreads.isMainThread && nodeThreads.workerData && nodeThreads.workerData.elysiumTask) {
      const { name, args, port } = nodeThreads.workerData;
      parentPost = (m) => port.postMessage(m);
      parentPoll = () => {
        let m;
        while ((m = nodeThreads.receiveMessageOnPort(port))) parentQueue.push(m.message.message);
      };
      runTask(name, args).then((r) => port.postMessage(r));
      return true;
    }
    if (typeof WorkerGlobalScope !== "undefined" && typeof self !== "undefined" && self instanceof WorkerGlobalScope) {
      parentPost = (m) => self.postMessage(m);
      // A browser worker hears its starter between turns: a task that waits
      // (`wait`) between tries gets its messages.
      self.onmessage = (e) => {
        // Only its starter can post to it, and those messages have no origin.
        if (e.origin !== "" && e.origin !== undefined) return;
        if (e.data && e.data.elysiumTask) runTask(e.data.name, e.data.args).then((r) => self.postMessage(r));
        else if (e.data && "message" in e.data) parentQueue.push(e.data.message);
      };
      return true;
    }
    return false;
  }

  // Development pages (`damn dev`): the program's top-level variables
  // live through a reload after a save. The page registers how to read and
  // set them, and its classes by name; just before reloading, the values go
  // to sessionStorage (numbers, text, lists, records, and class instances by
  // their class's name), and the new build puts each one back whose kind
  // hasn't changed, when its game starts (or before a page shows). All or
  // nothing: when one value can't be kept (a function, a socket) or put
  // back (its class is gone), none is, so the state is never half old.
  let kept = null;
  const keepKey = () => "damn:keep:" + (typeof location !== "undefined" ? location.pathname : "");
  const CLASS = "\u0000class";
  const kindOf = (v) => (v === null || v === undefined ? "nil" : Array.isArray(v) ? "list" : typeof v === "object" && Object.getPrototypeOf(v) !== Object.prototype ? "class " + v.constructor.name : typeof v);
  function encodeKept(v, classes) {
    if (v === null || v === undefined || ["number", "string", "boolean"].includes(typeof v)) return v ?? null;
    if (Array.isArray(v)) return v.map((x) => encodeKept(x, classes));
    if (v instanceof Set) return { [CLASS]: "\u0000set", items: [...v].map((x) => encodeKept(x, classes)) };
    if (typeof v === "object") {
      const proto = Object.getPrototypeOf(v);
      const fields = {};
      for (const [k, x] of Object.entries(v)) fields[k] = encodeKept(x, classes);
      if (proto === Object.prototype || proto === null) return fields;
      const name = v.constructor && v.constructor.name;
      if (name && classes[name] && classes[name].prototype === proto) return { [CLASS]: name, fields };
    }
    throw new Error("can't keep");
  }
  // A dict is a handle ("dict_2") into the runtime's table, which a reload
  // starts afresh: the kept dicts get new handles, and `handles` says which.
  let handles = new Map();
  function decodeKept(v, classes) {
    if (typeof v === "string") return handles.has(v) ? handles.get(v) : v;
    if (v === null || typeof v !== "object") return v;
    if (Array.isArray(v)) return v.map((x) => decodeKept(x, classes));
    if (v[CLASS] === "\u0000set") return new Set(v.items.map((x) => decodeKept(x, classes)));
    if (CLASS in v) {
      const cls = classes[v[CLASS]];
      if (!cls) throw new Error("class gone");
      const obj = Object.create(cls.prototype);
      for (const [k, x] of Object.entries(v.fields)) obj[k] = decodeKept(x, classes);
      return obj;
    }
    const out = {};
    for (const [k, x] of Object.entries(v)) out[k] = decodeKept(x, classes);
    return out;
  }
  function keep(get, set, classes) {
    if (typeof sessionStorage === "undefined") return null;
    const named = () => (classes ? classes() : {});
    kept = { get, set, named, restored: false };
    globalThis.__elysiumKeep = () => {
      try {
        const now = get(), out = {}, kinds = {};
        for (const [k, v] of Object.entries(now)) {
          out[k] = encodeKept(v, named());
          kinds[k] = kindOf(v);
        }
        const tables = [...dicts].map(([h, d]) => [h, [...d].map(([k, x]) => [k, encodeKept(x, named())])]);
        let setup = [];
        try { setup = game._setup(); } catch {}
        sessionStorage.setItem(keepKey(), JSON.stringify({ values: out, kinds, dicts: tables, setup }));
      } catch {
        try { sessionStorage.removeItem(keepKey()); } catch {}
      }
    };
    return null;
  }
  // A debug page's top-level values, for its inspector.
  function globals() { return kept ? kept.get() : null; }
  function restoreKept() {
    if (!kept || kept.restored || typeof sessionStorage === "undefined") return null;
    kept.restored = true;
    try {
      const text = sessionStorage.getItem(keepKey());
      if (!text) return null;
      sessionStorage.removeItem(keepKey());
      const saved = JSON.parse(text), now = kept.get(), back = {};
      if (!saved || !saved.values) return null;
      handles = new Map((saved.dicts || []).map(([h]) => [h, dict.create()]));
      for (const [h, entries] of saved.dicts || []) {
        const d = dicts.get(handles.get(h));
        for (const [k, x] of entries) d.set(decodeKept(k, kept.named()), decodeKept(x, kept.named()));
      }
      for (const [k, v] of Object.entries(saved.values)) {
        // A variable gone from the program, or now of another kind, starts
        // fresh; a nil one takes the kept value (a list filled later).
        if (!(k in now)) continue;
        const was = saved.kinds[k], is = kindOf(now[k]);
        if (was !== is && is !== "nil" && was !== "nil") continue;
        back[k] = decodeKept(v, kept.named());
      }
      kept.set(back);
      try { game._setupAgain(saved.setup); } catch {}
    } catch {}
    return null;
  }

  function runMain(main) {
    if (asTask()) return;
    // A Cloudflare Worker (--target worker): `main` runs on the first
    // request, where a Worker may do its work (not while it loads).
    if (globalThis.__elyWorker) { workerMain = main; return; }
    // An error nothing waits for, in an async func called without `await`:
    // it's reported, and the program goes on.
    if (isNode) process.on("unhandledRejection", (e) => { report(e); flush(); });
    try {
      const r = main();
      if (r && typeof r.then === "function") r.then(flush, report);
      else flush();
    } catch (e) {
      report(e);
    }
  }

  // ---------- modules ----------
  const needNode = (what) => { if (!nodeFs) panic(what + " isn't available in the browser"); };
  // What's typed or piped in, read as it's asked for (Node only; a page has
  // none). Bytes read past a line wait in `stdinRest`.
  let stdinRest = null, stdinDone = false;
  function stdinMore() {
    if (stdinDone) return false;
    const b = Buffer.alloc(65536);
    for (;;) {
      try {
        const n = nodeFs.readSync(0, b, 0, b.length, null);
        if (n === 0) { stdinDone = true; return false; }
        stdinRest = stdinRest ? Buffer.concat([stdinRest, b.subarray(0, n)]) : Buffer.from(b.subarray(0, n));
        return true;
      } catch (e) {
        if (e.code === "EAGAIN") { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10); continue; }
        stdinDone = true;
        return false;
      }
    }
  }
  function readLine() {
    if (!nodeFs) return null;
    for (;;) {
      const i = stdinRest ? stdinRest.indexOf(10) : -1;
      if (i >= 0) {
        const line = stdinRest.subarray(0, i).toString("utf8");
        stdinRest = stdinRest.subarray(i + 1);
        return line.endsWith("\r") ? line.slice(0, -1) : line;
      }
      if (!stdinMore()) {
        if (!stdinRest || !stdinRest.length) return null;
        const line = stdinRest.toString("utf8");
        stdinRest = null;
        return line;
      }
    }
  }
  function readAll() {
    if (!nodeFs) return "";
    while (stdinMore());
    const all = stdinRest ? stdinRest.toString("utf8") : "";
    stdinRest = null;
    return all;
  }
  const console_ = {
    print, write: writeOut, log: print, info: print, debug: print,
    warn: (...a) => writeErr(a.map((x) => show(x)).join("") + "\n"),
    error: (...a) => writeErr(a.map((x) => show(x)).join("") + "\n"),
    readLine, readAll,
  };
  const fs = {
    readFile: (p) => { needNode("fs"); try { return nodeFs.readFileSync(p, "utf8"); } catch { return null; } },
    remove: (p) => { needNode("fs"); try { nodeFs.rmSync(p, { recursive: true }); return true; } catch { return false; } },
    writeFile: (p, s) => { needNode("fs"); nodeFs.writeFileSync(p, String(s)); return true; },
    // Bytes as numbers from 0 to 255 (a number past that keeps its lowest 8 bits).
    readBytes: (p) => { needNode("fs"); try { return Array.from(nodeFs.readFileSync(p)); } catch { return null; } },
    writeBytes: (p, b) => { needNode("fs"); try { nodeFs.writeFileSync(p, Uint8Array.from(b, (x) => Number(x) & 255)); return true; } catch { return false; } },
    appendFile: (p, s) => { needNode("fs"); nodeFs.appendFileSync(p, String(s)); return true; },
    appendBytes: (p, b) => { needNode("fs"); try { nodeFs.appendFileSync(p, Uint8Array.from(b, (x) => Number(x) & 255)); return true; } catch { return false; } },
    size: (p) => { needNode("fs"); try { const st = nodeFs.statSync(p); return st.isFile() ? st.size : null; } catch { return null; } },
    readRange: (p, start, count) => {
      needNode("fs");
      let fd;
      try {
        fd = nodeFs.openSync(p, "r");
        const n = Math.max(0, Number(count)), buf = Buffer.alloc(n);
        let got = 0;
        while (got < n) { const k = nodeFs.readSync(fd, buf, got, n - got, Math.max(0, Number(start)) + got); if (k === 0) break; got += k; }
        return Array.from(buf.subarray(0, got));
      } catch { return null; } finally { if (fd !== undefined) nodeFs.closeSync(fd); }
    },
    exists: (p) => { needNode("fs"); return nodeFs.existsSync(p); },
    removeFile: (p) => { needNode("fs"); try { nodeFs.unlinkSync(p); return true; } catch { return false; } },
    createDir: (p) => { needNode("fs"); nodeFs.mkdirSync(p, { recursive: true }); return true; },
    removeDir: (p) => { needNode("fs"); try { nodeFs.rmSync(p, { recursive: true }); return true; } catch { return false; } },
    rename: (a, b) => { needNode("fs"); try { nodeFs.renameSync(a, b); return true; } catch { return false; } },
    copyFile: (a, b) => { needNode("fs"); try { nodeFs.copyFileSync(a, b); return true; } catch { return false; } },
    listDir: (p) => { needNode("fs"); return nodeFs.readdirSync(p); },
  };
  const string = {};
  for (const k of Object.keys(stringMethods)) string[k] = (s, ...a) => stringMethods[k](String(s), ...a);
  // regex: the pattern comes first. Patterns mean what they mean natively
  // (Rust's regex): Unicode-aware (`\p{L}`, `.` over a whole character) and
  // with inline flags at the start (`(?i)`, `(?s)`, `(?m)`), which JavaScript
  // writes as flags instead.
  const dnRegex = (p, extra) => {
    let src = String(p), flags = extra || "";
    const lead = /^\(\?([imsx]+)\)/.exec(src);
    if (lead) {
      src = src.slice(lead[0].length);
      for (const f of lead[1]) if (f !== "x" && !flags.includes(f)) flags += f;
    }
    try { return new RegExp(src, flags + "u"); } catch (_) { return new RegExp(src, flags); }
  };
  const regex = {
    test: (p, s) => dnRegex(p).test(s),
    match: (p, s) => { const m = String(s).match(dnRegex(p)); return m ? m[0] : null; },
    matchAll: (p, s) => [...String(s).matchAll(dnRegex(p, "g"))].map((m) => m[0]),
    search: (p, s) => String(s).search(dnRegex(p)),
    replace: (p, s, r) => String(s).replace(dnRegex(p, "g"), r),
    split: (p, s) => String(s).split(dnRegex(p)),
  };
  const pad = (n) => String(n).padStart(2, "0");
  // datetime: whole seconds since 1970 (Unix time), read in local time,
  // as on the native target.
  const D = (t) => new Date(t * 1000);
  const datetime = {
    now: () => Math.floor(Date.now() / 1000),
    nowMs: () => Date.now(),
    parse: (s) => { const t = Date.parse(s); return Number.isNaN(t) ? null : Math.floor(t / 1000); },
    fromTimestamp: (t) => D(t).toISOString(),
    addMinutes: (t, n) => t + n * 60,
    addSeconds: (t, n) => t + n,
    timestamp: (t) => t,
    year: (t) => D(t).getFullYear(),
    month: (t) => D(t).getMonth() + 1,
    day: (t) => D(t).getDate(),
    hour: (t) => D(t).getHours(),
    minute: (t) => D(t).getMinutes(),
    second: (t) => D(t).getSeconds(),
    weekday: (t) => D(t).getDay(),
    offset: (t) => -D(t).getTimezoneOffset(),
    // When a schedule runs next after `from`: an interval from then, a clock
    // schedule at its next local time; nil for one it doesn't understand.
    nextRun: (spec, from) => (cronOf(spec) !== null ? nextRun(spec, from) : intervalKnown(spec) ? from + Math.round(intervalMs(spec) / 1000) : null),
    addDays: (t, n) => t + n * 86400,
    addHours: (t, n) => t + n * 3600,
    diffSeconds: (a, b) => a - b,
    format: (t, f) => {
      const d = D(t);
      const map = { "%Y": d.getFullYear(), "%m": pad(d.getMonth() + 1), "%d": pad(d.getDate()), "%H": pad(d.getHours()), "%M": pad(d.getMinutes()), "%S": pad(d.getSeconds()) };
      return String(f ?? "%Y-%m-%d %H:%M:%S").replace(/%[YmdHMS]/g, (k) => map[k]);
    },
    toString: (t) => D(t).toISOString(),
  };

  const math = {
    sqrt: Math.sqrt, abs: Math.abs, floor: Math.floor, ceil: Math.ceil,
    // Halves away from zero, as `.round()` and the other targets do.
    round: (x) => whole(Math.sign(x) * Math.round(Math.abs(x))),
    pow: Math.pow, min: Math.min, max: Math.max, sin: Math.sin, cos: Math.cos, tan: Math.tan,
    asin: Math.asin, acos: Math.acos, atan: Math.atan, atan2: Math.atan2, hypot: (a, b) => Math.hypot(a, b),
    log: Math.log, exp: Math.exp, random: Math.random, pi: Math.PI, e: Math.E, PI: Math.PI, E: Math.E,
    square: (x) => x * x, double: (x) => x + x,
    log2: Math.log2, log10: Math.log10,
    mean: (xs) => { const a = asArray(xs); return a.length ? a.reduce((p, b) => p + Number(b), 0) / a.length : 0; },
    dot: (a, b) => { a = asArray(a); b = asArray(b); let d = 0; for (let i = 0; i < Math.min(a.length, b.length); i++) d += a[i] * b[i]; return d; },
    euclidean: (a, b) => { a = asArray(a); b = asArray(b); let d = 0; for (let i = 0; i < Math.min(a.length, b.length); i++) d += (a[i] - b[i]) ** 2; return Math.sqrt(d); },
    sum: (xs) => asArray(xs).reduce((a, b) => a + Number(b), 0),
    cosineSimilarity: (a, b) => {
      a = asArray(a); b = asArray(b);
      let dot = 0, na = 0, nb = 0;
      for (let i = 0; i < Math.min(a.length, b.length); i++) { dot += a[i] * b[i]; na += a[i] * a[i]; nb += b[i] * b[i]; }
      return na && nb ? dot / Math.sqrt(na * nb) : 0;
    },
  };
  // What an imported enum is called in its own file (`two_Sender` is `Sender`).
  const enumsWritten = new Map();
  const enumWritten = (name, written) => { enumsWritten.set(name, written); };
  const jsonText = (v) => {
    const t = JSON.stringify(v);
    if (typeof t !== "string" || !(t.includes('"__js":') || t.includes('"$enum":'))) return t;
    // JavaScript's null and dates, from a ported package, as JSON has them;
    // an enum's value with its own file's name and its fields.
    return JSON.stringify(v, (_, x) => {
      if (isJsNull(x)) return null;
      if (isJsDate(x)) return new Date(x.time).toJSON();
      if (x !== null && typeof x === "object" && x.$enum && Array.isArray(x.$v)) {
        const { $v, ...rest } = x;
        return { ...rest, $enum: enumsWritten.get(x.$enum) ?? x.$enum };
      }
      return x;
    });
  };
  const asArray = (v) => (typeof v === "string" ? (json.parse(v) || []) : Array.isArray(v) ? v : []);
  const json = {
    buildArray: (...items) => items,
    free: () => null,
    parse: (s) => { try { return JSON.parse(s); } catch { return null; } },
    stringify: (v) => jsonText(v),
    // `json.get(v, "choices.0.message.content")` walks a path; missing is nil.
    get: (v, k) => {
      let o = typeof v === "string" ? json.parse(v) : v;
      const path = typeof k === "string" && k.includes(".") ? k.split(".") : [k];
      for (const p of path) { if (o == null || typeof o !== "object" || o[p] === undefined) return null; o = o[p]; }
      return o;
    },
    buildObject: (...kv) => { const o = {}; for (let i = 0; i + 1 < kv.length; i += 2) o[kv[i]] = kv[i + 1]; return o; },
    buildMessage: (role, content) => ({ role, content }),
  };
  const set = {
    create: () => new Set(),
    add: (s, v) => { s.add(v); return null; },
    has: (s, v) => s.has(v),
    delete: (s, v) => s.delete(v),
    values: (s) => [...s],
    length: (s) => s.size,
    clear: (s) => { s.clear(); return null; },
    free: () => null,
    union: (a, b) => new Set([...a, ...b]),
    intersection: (a, b) => new Set([...a].filter((x) => b.has(x))),
    difference: (a, b) => new Set([...a].filter((x) => !b.has(x))),
    subset: (a, b) => [...a].every((x) => b.has(x)),
  };
  // dict: values are handles (strings), as on the native target.
  const dicts = new Map();
  let dictCount = 0;
  const dictOf = (h) => { const d = dicts.get(h); if (!d) panic("no dict " + show(h, undefined, true) + " (it was freed or never created)"); return d; };
  const dict = {
    create: () => { const h = "dict_" + (++dictCount); dicts.set(h, new Map()); return h; },
    set: (h, k, v) => { dictOf(h).set(k, v); return null; },
    get: (h, k) => { const d = dictOf(h); return d.has(k) ? d.get(k) : null; },
    has: (h, k) => dictOf(h).has(k),
    delete: (h, k) => dictOf(h).delete(k),
    keys: (h) => [...dictOf(h).keys()],
    values: (h) => [...dictOf(h).values()],
    length: (h) => dictOf(h).size,
    clear: (h) => { dictOf(h).clear(); return null; },
    free: (h) => { dicts.delete(h); return null; },
  };
  // The same reading as the native runtime's `flags` (minimist's rules).
  function envFlags(args, switches) {
    const out = { _: [] };
    for (let i = 0; i < args.length; i++) {
      const a = String(args[i]);
      if (a === "--") { out._.push(...args.slice(i + 1).map(String)); break; }
      if (a.startsWith("--")) {
        const name = a.slice(2), eq = name.indexOf("=");
        if (eq >= 0) out[name.slice(0, eq)] = name.slice(eq + 1);
        else if (name.startsWith("no-") && !switches.includes(name)) out[name.slice(3)] = false;
        else if (!switches.includes(name) && i + 1 < args.length && !String(args[i + 1]).startsWith("-")) out[name] = String(args[++i]);
        else out[name] = true;
      } else if (a.length > 1 && a[0] === "-" && !/^[0-9]/.test(a.slice(1))) {
        for (const c of a.slice(1)) out[c] = true;
      } else out._.push(a);
    }
    return out;
  }
  // `storage`: texts an app keeps between runs. In a page: localStorage. On
  // Node: a JSON file in the app's data folder (ELYSIUM_DATA_DIR names
  // another), the same file the native target uses.
  // share.file(name, bytes): a page offers it as a download; Node puts it
  // in the Downloads folder and gives its path.
  const toBytes = (b) => Uint8Array.from(Array.isArray(b) ? b : [], (n) => Number(n) & 255);
  const share = {
    file: (name, bytes) => {
      let n = String(name ?? "").split(/[\/\\]/).pop().trim().replace(/^\.+/, "");
      if (!n) n = "file";
      const data = toBytes(bytes);
      if (typeof document !== "undefined") {
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([data]));
        a.download = n;
        document.body.append(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(a.href), 10000);
        return null;
      }
      needNode("share.file");
      const path = nodeRequire("path"), os = nodeRequire("os");
      let dir = path.join(os.homedir(), "Downloads");
      if (!nodeFs.existsSync(dir)) dir = ".";
      const dot = n.lastIndexOf("."), stem = dot > 0 ? n.slice(0, dot) : n, ext = dot > 0 ? n.slice(dot) : "";
      // "wx" creates the file only if it isn't there, so nothing written in
      // between is overwritten: on EEXIST, the next name.
      for (let k = 1; k < 1000; k++) {
        const p = path.join(dir, k === 1 ? n : `${stem} (${k})${ext}`);
        try { nodeFs.writeFileSync(p, data, { flag: "wx" }); return p; } catch (e) { if (!e || e.code !== "EEXIST") return null; }
      }
      return null;
    },
    // A browser with Web Share opens its share sheet (from a click); one
    // without, and Node, copy it (a link: its address).
    text: (text) => shareText(show(text), false, null),
    link: (url, title) => shareText(show(url), true, title == null ? null : show(title)),
  };
  function shareText(text, link, title) {
    if (typeof navigator !== "undefined" && typeof document !== "undefined" && typeof navigator.share === "function") {
      const data = link ? (title != null ? { url: text, title } : { url: text }) : { text };
      if (!navigator.canShare || navigator.canShare(data)) {
        navigator.share(data).catch((e) => { if (!(e && e.name === "AbortError")) clipboard.copy(text); });
        return true;
      }
    }
    return clipboard.copy(text);
  }
  // clipboard.copy(text) and clipboard.copyPicture(png): a page asks the
  // browser (from a click); Node, the system's tool.
  const clipboard = (() => {
    const run = (cmd, args, input) => {
      try { return nodeRequire("child_process").spawnSync(cmd, args, { input, stdio: ["pipe", "ignore", "ignore"] }).status === 0; } catch { return false; }
    };
    const copyText = (t) => process.platform === "darwin" ? run("pbcopy", [], t)
      : process.platform === "win32" ? run("powershell", ["-NoProfile", "-Command", "$input | Out-String -Stream | Set-Clipboard"], t)
      : run("wl-copy", [], t) || run("xclip", ["-selection", "clipboard"], t) || run("xsel", ["--clipboard", "--input"], t);
    const copyPng = (png) => {
      if (process.platform !== "darwin" && process.platform !== "win32") return run("wl-copy", ["--type", "image/png"], png) || run("xclip", ["-selection", "clipboard", "-t", "image/png"], png);
      const path = nodeRequire("path"), os = nodeRequire("os");
      let tmp, file;
      try {
        tmp = nodeFs.mkdtempSync(path.join(os.tmpdir(), "damn-copy-"));
        file = path.join(tmp, "picture.png");
        nodeFs.writeFileSync(file, png, { flag: "wx", mode: 0o600 });
      } catch { return false; }
      const ok = process.platform === "darwin"
        ? run("osascript", ["-e", `set the clipboard to (read (POSIX file "${file.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}") as «class PNGf»)`], "")
        : run("powershell", ["-NoProfile", "-STA", "-Command", `Add-Type -AssemblyName System.Windows.Forms, System.Drawing; [System.Windows.Forms.Clipboard]::SetImage([System.Drawing.Image]::FromFile('${file.replace(/'/g, "''")}'))`], "");
      try { nodeFs.rmSync(tmp, { recursive: true, force: true }); } catch {}
      return ok;
    };
    return {
      copy: (text) => {
        const t = show(text);
        if (typeof document !== "undefined") {
          if (!navigator.clipboard) return false;
          navigator.clipboard.writeText(t).catch((e) => console.warn("the text could not be copied: " + e));
          return true;
        }
        return nodeFs ? copyText(t) : false;
      },
      copyPicture: (png) => {
        const data = toBytes(png);
        if (data.length < 8 || data[0] !== 0x89 || data[1] !== 0x50) return false;
        if (typeof document !== "undefined") {
          if (!navigator.clipboard || typeof ClipboardItem !== "function") return false;
          navigator.clipboard.write([new ClipboardItem({ "image/png": new Blob([data], { type: "image/png" }) })]).catch((e) => console.warn("the picture could not be copied: " + e));
          return true;
        }
        return nodeFs ? copyPng(Buffer.from(data)) : false;
      },
    };
  })();
  // files.pick(options, done): the user chooses files, and done gets each
  // as {name, type, size, bytes, path}; nothing is called when they cancel. A
  // page shows the browser's own chooser (from a click); `"camera"`
  // ("back" or "front") opens a phone's camera. Node opens the system's
  // file dialog. ELYSIUM_PICK_FILES (paths, separated as in PATH) answers
  // it without one, for tests.
  const fileTypes = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", bmp: "image/bmp", heic: "image/heic", svg: "image/svg+xml", pdf: "application/pdf", txt: "text/plain", csv: "text/csv", json: "application/json", html: "text/html", mp4: "video/mp4", mov: "video/quicktime", mp3: "audio/mpeg", wav: "audio/wav", zip: "application/zip", webm: "video/webm", mkv: "video/x-matroska", m4v: "video/x-m4v", avi: "video/x-msvideo", m4a: "audio/mp4", aac: "audio/aac", flac: "audio/flac", ogg: "audio/ogg" };
  const typeOfName = (n) => fileTypes[String(n).split(".").pop().toLowerCase()] || "application/octet-stream";
  // What `accept` lets through, as extensions (for the system dialogs).
  const acceptExts = (accept) => {
    const out = [];
    for (const a of accept) {
      const t = String(a).trim().toLowerCase();
      if (t.startsWith(".")) out.push(t.slice(1));
      else if (t.endsWith("/*")) { const top = t.slice(0, -1); for (const [e, m] of Object.entries(fileTypes)) if (m.startsWith(top)) out.push(e); }
      else for (const [e, m] of Object.entries(fileTypes)) if (m === t) out.push(e);
    }
    return [...new Set(out)];
  };
  const pickOptions = (o) => {
    const acc = o && o.accept != null ? (Array.isArray(o.accept) ? o.accept : [o.accept]).map(String) : [];
    return { accept: acc, multiple: !!(o && o.multiple === true), read: !(o && o.read === false), camera: o && o.camera != null ? String(o.camera) : "" };
  };
  const filesOfPaths = (paths, read) => {
    const out = [];
    for (const p of paths) {
      try {
        const st = nodeFs.statSync(p);
        if (!st.isFile()) continue;
        const b = read ? nodeFs.readFileSync(p) : [];
        out.push({ name: nodeRequire("path").basename(p), type: typeOfName(p), size: read ? b.length : st.size, bytes: Array.from(b), path: p });
      } catch {}
    }
    return out;
  };
  // The system's file dialog: the chosen paths ([] when cancelled).
  const systemPick = ({ accept, multiple }) => {
    const exts = acceptExts(accept);
    const cp = nodeRequire("child_process");
    const run = (cmd, args) => { try { const r = cp.spawnSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }); return r.status === 0 ? r.stdout : null; } catch { return null; } };
    let out;
    if (process.platform === "darwin") {
      const types = exts.length ? ` of type {${exts.map((e) => JSON.stringify(e)).join(", ")}}` : "";
      out = run("osascript", ["-e", `set fs to choose file${types}${multiple ? " with multiple selections allowed" : ""}`, "-e", "if class of fs is not list then set fs to {fs}", "-e", 'set out to ""', "-e", "repeat with f in fs", "-e", "set out to out & POSIX path of f & linefeed", "-e", "end repeat", "-e", "out"]);
    } else if (process.platform === "win32") {
      const filter = exts.length ? `Files|${exts.map((e) => "*." + e).join(";")}` : "All files|*.*";
      out = run("powershell", ["-NoProfile", "-STA", "-Command", `Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '${filter}'; $d.Multiselect = $${multiple ? "true" : "false"}; if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join [char]10 }`]);
    } else {
      const filter = exts.length ? ["--file-filter=Files | " + exts.map((e) => "*." + e).join(" ")] : [];
      out = run("zenity", ["--file-selection", ...(multiple ? ["--multiple", "--separator=\n"] : []), ...filter]);
      if (out == null) out = run("kdialog", ["--getopenfilename", ".", exts.map((e) => "*." + e).join(" "), ...(multiple ? ["--multiple", "--separate-output"] : [])]);
    }
    return String(out || "").split(/\r?\n/).map((l) => l.trim()).filter((l) => l !== "");
  };
  const files = {
    pick: (options, done) => {
      const o = pickOptions(options);
      const given = isNode && process.env.ELYSIUM_PICK_FILES != null ? process.env.ELYSIUM_PICK_FILES : null;
      if (given != null) {
        const got = filesOfPaths(given.split(nodeRequire("path").delimiter).filter((p) => p !== "").slice(0, o.multiple ? undefined : 1), o.read);
        if (got.length) resumed(done(got));
        return null;
      }
      if (typeof document !== "undefined") {
        const input = document.createElement("input");
        input.type = "file";
        input.style.display = "none";
        if (o.accept.length) input.accept = o.accept.join(",");
        if (o.multiple) input.multiple = true;
        if (o.camera) input.setAttribute("capture", o.camera === "front" ? "user" : "environment");
        input.addEventListener("change", async () => {
          const got = await filesOfList(input.files, o.read);
          input.remove();
          if (got.length) resumed(done(got));
        });
        input.addEventListener("cancel", () => input.remove());
        document.body.append(input);
        input.click();
        return null;
      }
      needNode("files.pick");
      const got = filesOfPaths(systemPick(o).slice(0, o.multiple ? undefined : 1), o.read);
      if (got.length) resumed(done(got));
      return null;
    },
    // Show a file in Finder, Explorer or the file manager: whether it could (a page can't).
    reveal: (path) => {
      if (typeof document !== "undefined" || !nodeFs) return false;
      let full;
      try { full = nodeFs.realpathSync(String(path)); } catch { return false; }
      if (process.env.ELYSIUM_BROWSER === "print") { process.stderr.write("reveal " + full + "\n"); return true; }
      const cp = nodeRequire("child_process");
      const dir = nodeFs.statSync(full).isDirectory() ? full : nodeRequire("path").dirname(full);
      try {
        if (process.platform === "darwin") return cp.spawnSync("open", ["-R", full], { stdio: "ignore" }).status === 0;
        if (process.platform === "win32") cp.spawn("explorer", [`/select,"${full}"`], { stdio: "ignore", detached: true, windowsVerbatimArguments: true }).unref();
        else cp.spawn("xdg-open", [dir], { stdio: "ignore", detached: true }).on("error", () => {}).unref();
        return true;
      } catch { return false; }
    },
  };
  // A page's File objects (a chooser's, a drop's, a paste's) as files.
  async function filesOfList(list, read) {
    const out = [];
    for (const f of Array.from(list || [])) {
      const b = read ? new Uint8Array(await f.arrayBuffer()) : [];
      out.push({ name: f.name || "pasted", type: f.type || typeOfName(f.name || ""), size: f.size, bytes: Array.from(b), path: null });
    }
    return out;
  }
  const storage = (() => {
    // damn.json's "storagePrefix" sets it ("" for an older site's own keys).
    const PREFIX = typeof globalThis.__elyStoragePrefix === "string" ? globalThis.__elyStoragePrefix : "damn:";
    // What visitors kept while the language was called Elysium is still
    // theirs: read where nothing is kept under the new name. A value set again
    // goes under the new one, and one removed goes under both.
    const BEFORE = PREFIX === "damn:" ? "elysium:" : null;
    let kept = null, file = null;
    const local = () => { try { return globalThis.localStorage ?? null; } catch (e) { return null; } };
    const folder = (language) => {
      const path = nodeRequire("path"), os = nodeRequire("os");
      if (process.env.ELYSIUM_DATA_DIR) return process.env.ELYSIUM_DATA_DIR;
      // `damn run` names it after the source file; a built program goes
      // by its own file's name.
      const app = process.env.ELYSIUM_APP || path.parse(process.argv[1] ?? "app").name || "app";
      const home = os.homedir();
      const base = process.platform === "win32" ? (process.env.APPDATA || home)
        : process.platform === "darwin" ? path.join(home, "Library", "Application Support")
        : (process.env.XDG_DATA_HOME && path.isAbsolute(process.env.XDG_DATA_HOME) ? process.env.XDG_DATA_HOME : path.join(home, ".local", "share"));
      return path.join(base, language, app);
    };
    const load = () => {
      if (kept) return kept;
      kept = new Map();
      const ls = !isNode ? local() : null;
      if (ls) {
        for (let i = 0; i < ls.length; i++) {
          const k = ls.key(i);
          if (k && k.startsWith(PREFIX)) kept.set(k.slice(PREFIX.length), ls.getItem(k));
        }
        for (let i = 0; BEFORE && i < ls.length; i++) {
          const k = ls.key(i);
          if (k && k.startsWith(BEFORE) && !kept.has(k.slice(BEFORE.length))) kept.set(k.slice(BEFORE.length), ls.getItem(k));
        }
      } else if (isNode) {
        file = nodeRequire("path").join(folder("Damn"), "storage.json");
        try {
          const fs = nodeRequire("fs");
          const from = fs.existsSync(file) ? file : nodeRequire("path").join(folder("Elysium"), "storage.json");
          const o = JSON.parse(fs.readFileSync(from, "utf8"));
          for (const [k, v] of Object.entries(o)) if (typeof v === "string") kept.set(k, v);
        } catch (e) { /* nothing kept yet */ }
      }
      return kept;
    };
    const put = (key, value) => {
      const ls = !isNode ? local() : null;
      if (ls) {
        try {
          if (value !== null) ls.setItem(PREFIX + key, value);
          else { ls.removeItem(PREFIX + key); if (BEFORE) ls.removeItem(BEFORE + key); }
        } catch (e) { /* full or blocked */ }
      } else if (isNode) {
        const fs = nodeRequire("fs"), path = nodeRequire("path");
        fs.mkdirSync(path.dirname(file), { recursive: true });
        // A new file put in place, so a crash mid-write keeps the old values.
        fs.writeFileSync(file + ".new", JSON.stringify(Object.fromEntries([...kept].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))), null, 2));
        fs.renameSync(file + ".new", file);
      }
    };
    // storage.session: the browser's sessionStorage, for as long as the tab
    // is open; elsewhere (or where the browser refuses it) in memory.
    const session = new Map();
    const tab = () => { try { return isNode ? null : globalThis.sessionStorage ?? null; } catch (e) { return null; } };
    return {
      _sessionGet: (key) => { const k = String(key); return tab()?.getItem(PREFIX + k) ?? session.get(k) ?? null; },
      _sessionSet: (key, value) => {
        const k = String(key), v = show(value), ss = tab();
        try { if (ss) { ss.setItem(PREFIX + k, v); session.delete(k); return null; } } catch (e) { ss.removeItem(PREFIX + k); /* full */ }
        session.set(k, v);
        return null;
      },
      _sessionRemove: (key) => { const k = String(key); tab()?.removeItem(PREFIX + k); session.delete(k); return null; },
      get: (key) => load().get(String(key)) ?? null,
      set: (key, value) => { const k = String(key), v = show(value); load().set(k, v); put(k, v); return null; },
      remove: (key) => { const k = String(key); if (load().delete(k)) put(k, null); return null; },
      has: (key) => load().has(String(key)),
      keys: () => [...load().keys()].sort(),
      clear: () => { for (const k of [...load().keys()]) { kept.delete(k); put(k, null); } return null; },
    };
  })();

  // Run another program (Node only): `{code, out, err}`; code -1 when it
  // couldn't start or took longer than timeoutSeconds.
  const processMod = {
    // `process.exit(code)`: what was printed goes out (it's written at once), then the program stops.
    exit: (code) => {
      if (!isNode) panic("process.exit stops a program on a computer: a page can't stop");
      flush();
      process.exit(Number(code) | 0);
    },
    run: (cmd, args, input, timeoutSeconds) => {
      if (!isNode) panic("process.run runs programs on a computer: in a page, ask a server to");
      const cp = nodeRequire("child_process");
      const secs = typeof timeoutSeconds === "number" && timeoutSeconds > 0 ? timeoutSeconds : 0;
      const r = cp.spawnSync(String(cmd), [...iter(args ?? [])].map((x) => (typeof x === "string" ? x : show(x))), {
        input: typeof input === "string" ? input : undefined, stdio: [typeof input === "string" ? "pipe" : "ignore", "pipe", "pipe"],
        encoding: "utf8", timeout: secs ? secs * 1000 : undefined, killSignal: "SIGKILL", maxBuffer: 256 * 1024 * 1024,
      });
      const out = r.stdout ?? "", err = r.stderr ?? "";
      if (r.error && r.error.code === "ETIMEDOUT") return { code: -1, out, err: cmd + " took longer than " + secs + " seconds and was stopped" };
      if (r.error) return { code: -1, out, err: "couldn't run " + cmd + ": " + r.error.message };
      if (r.status === null) return { code: -1, out, err: cmd + " took longer than " + secs + " seconds and was stopped" };
      return { code: r.status, out, err };
    },
  };

  // The language of a page of a site in several languages: its folder
  // (example.com/es/), when it's one of those damn.json's `languages`
  // lists (the page's <meta name="ely-languages">); nil at the root.
  let pageLang;
  const pageLanguage = () => {
    if (pageLang !== undefined) return pageLang;
    pageLang = null;
    if (isNode || typeof document === "undefined" || typeof document.querySelector !== "function" || typeof location === "undefined") return pageLang;
    const m = document.querySelector('meta[name="ely-languages"]');
    if (!m || !m.content) return pageLang;
    const langs = m.content.split(" ").filter(Boolean);
    const p = document.querySelector('meta[name="ely-paths"]');
    const base = p && p.content && p.content !== "1" ? p.content.replace(/\/+$/, "") : "";
    const segs = (location.pathname || "/").split("/").filter(Boolean).map((s) => { try { return decodeURIComponent(s); } catch { return s; } });
    let at;
    if (p) {
      // With real paths: the folder right under the site's own.
      const under = base.split("/").filter(Boolean).length;
      at = segs[under];
    } else {
      // Screens in the hash: the folder the page is in.
      if (segs.length && /\.html?$/.test(segs[segs.length - 1])) segs.pop();
      at = segs[segs.length - 1];
    }
    if (at != null && langs.includes(at)) pageLang = at;
    return pageLang;
  };
  const env = {
    // In a Worker, its variables and secrets (wrangler.toml's [vars],
    // `wrangler secret put`); a binding that isn't text (a KV namespace) isn't one.
    get: (k) => {
      if (workerEnv && typeof workerEnv[k] === "string") return workerEnv[k];
      if (workerEnv && workerEnv[k] != null && typeof workerEnv[k] === "object" && !("fetch" in workerEnv[k]) && !("get" in workerEnv[k])) return JSON.stringify(workerEnv[k]);
      return isNode && process.env ? process.env[k] ?? null : null;
    },
    has: (k) => (workerEnv && typeof workerEnv[k] === "string") || (isNode && process.env ? k in process.env : false),
    set: (k, v) => { if (isNode) process.env[k] = String(v); return null; },
    // One language's messages, from its own file beside the page (text-es.js:
    // a web build puts only the default language in app.js). The page of that
    // language has loaded it before app.js; another language's, chosen later,
    // is fetched here, once. nil when there's none (or no connection).
    pageMessages: (lang) => {
      const have = globalThis.__elyText || (globalThis.__elyText = {});
      if (Object.prototype.hasOwnProperty.call(have, lang)) return have[lang];
      const file = (globalThis.__elyTextFiles || {})[lang];
      if (!file || typeof XMLHttpRequest === "undefined") return null;
      let book = null;
      try {
        const r = new XMLHttpRequest();
        r.open("GET", file, false);
        r.send();
        if (r.status === 200) book = JSON.parse(r.responseText.slice(r.responseText.indexOf("]=") + 2).replace(/;\s*$/, ""));
      } catch { /* the default language's text shows */ }
      return (have[lang] = book);
    },
    // What's printed goes to a terminal, not to a file, a program or a console.
    terminal: () => isNode && !!(process.stdout && process.stdout.isTTY),
    // The user's languages, most wanted first: the browser's, or on Node the
    // system's (LANGUAGE's list, then LC_ALL, LC_MESSAGES, LANG).
    languages: () => {
      if (!isNode && typeof navigator !== "undefined") {
        const ls = navigator.languages && navigator.languages.length ? navigator.languages : navigator.language ? [navigator.language] : [];
        const own = pageLanguage();
        return [...new Set([...(own ? [own] : []), ...ls.map(String)])];
      }
      const out = [];
      if (isNode && process.env) {
        for (const name of ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]) {
          for (const v of String(process.env[name] || "").split(":")) {
            const t = v.trim();
            if (t && t !== "C" && t !== "POSIX" && !t.startsWith("C.") && !out.includes(t)) out.push(t);
          }
        }
      }
      return out;
    },
    // The full path of a file in the program's `assets` folder: the source's
    // own under `damn run`, else the one beside the program, or here.
    resource: (name) => {
      if (!isNode || !nodeFs) return null;
      const path = nodeRequire("path");
      const n = String(name).replace(/^assets\//, "");
      if (n === "" || path.isAbsolute(n) || n.split(/[\\/]/).some((x) => x === "" || x === "." || x === "..")) return null;
      const places = [process.env.ELYSIUM_ASSETS, process.argv[1] && path.join(path.dirname(process.argv[1]), "assets"), "assets"];
      for (const d of places) if (d && nodeFs.existsSync(path.join(d, n))) return nodeFs.realpathSync(path.join(d, n));
      return null;
    },
    // `damn run file -- a b` passes them in ELYSIUM_ARGS; a program run
    // by itself has its own.
    args: () => {
      if (!isNode) return [];
      const given = process.env.ELYSIUM_ARGS;
      if (given != null) { try { const xs = JSON.parse(given); if (Array.isArray(xs)) return xs.map(String); } catch {} }
      return process.argv.slice(2);
    },
    flags: (switches) => envFlags(env.args(), switches || []),
  };
  const exception = {
    create: createException,
    message: (e) => (e && e.$exception ? e.message : messageOf(e)),
    stackTrace: (e) => (e && e.stack) || "",
    print: (e) => writeErr("Exception: " + (e ? exception.message(e) : "nil") + "\n"),
  };
  let uniqueCount = 0;
  const unique = {
    create: (description) => Object.freeze({ $unique: ++uniqueCount, description: description ?? null }),
    create_nil: () => unique.create(null),
    description: (u) => u.description,
    toString: (u) => show(u),
    equals: (a, b) => a === b,
  };
  const jsobject = {
    freeze: (o) => Object.freeze(o), keys: (o) => Object.keys(o), values: (o) => Object.values(o),
    entries: (o) => Object.entries(o), assign: (...o) => Object.assign(...o), create: (p) => Object.create(p ?? null),
    is: (a, b) => Object.is(a, b), hasOwn: (o, k) => Object.prototype.hasOwnProperty.call(o, k),
  };
  // `js`: JavaScript's own meaning, for code ported from JavaScript (the
  // native and Dart runtimes give the same results).
  // JavaScript's `null` is the record {"__js": "null"}; nil is `undefined`.
  // (`__js` first: counting a large record's keys on every read would be slow.)
  const isJsNull = (v) => v !== null && typeof v === "object" && v.__js === "null" && !Array.isArray(v) && Object.keys(v).length === 1;
  const jsEmpty = (v) => v === null || v === undefined || isJsNull(v);
  const jsTruthy = (v) => !!v && !isJsNull(v);
  // A date is the record {"__js": "date", "time": ms}, on every target; here
  // JavaScript's own Date does the arithmetic.
  const isJsDate = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && v.__js === "date";
  const jsDateMethods = new Set(["getTime", "valueOf", "getFullYear", "getMonth", "getDate", "getDay", "getHours", "getMinutes", "getSeconds", "getMilliseconds",
    "getUTCFullYear", "getUTCMonth", "getUTCDate", "getUTCDay", "getUTCHours", "getUTCMinutes", "getUTCSeconds", "getUTCMilliseconds",
    "getTimezoneOffset", "setTime", "setMilliseconds", "setSeconds", "setMinutes", "setHours", "setDate", "setMonth", "setFullYear",
    "setUTCMilliseconds", "setUTCSeconds", "setUTCMinutes", "setUTCHours", "setUTCDate", "setUTCMonth", "setUTCFullYear",
    "toISOString", "toJSON", "toString", "toDateString", "toTimeString", "toUTCString", "toGMTString"]);
  // `String(date)` without the zone's name in brackets, which only some targets know.
  const jsDateText = (d) => String(d).replace(/ \([^)]*\)$/, "");
  // The classes ported code defined, and a method found on an object's
  // class or the classes it extends (JavaScript's prototype chain).
  const jsClasses = new Map();
  const jsPlainClass = (c) => { const at = c.indexOf("#"); return at < 0 ? c : c.slice(0, at); };
  // JavaScript's own kinds of error, and an exception's name and message:
  // `TypeError: x is odd` names its kind.
  const jsErrors = ["Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "EvalError", "URIError"];
  const jsErrorParts = (text) => {
    const at = text.indexOf(": ");
    return at > 0 && jsErrors.includes(text.slice(0, at)) ? [text.slice(0, at), text.slice(at + 2)] : ["Error", text];
  };
  const jsErrorText = (name, message) => (message === "" ? name : name === "" ? message : name + ": " + message);
  // Whether the record's class is `base` (as its module named it), or extends it.
  const jsExtends = (v, base) => {
    let c = v !== null && typeof v === "object" && !Array.isArray(v) ? v.__class : undefined;
    while (typeof c === "string") {
      // (`js.error("TypeError", ..)` has no class in the table: an Error too.)
      const p = jsPlainClass(c);
      if (p.endsWith(base) || (base === "JsError__" && jsErrors.some((e) => p.endsWith(`Js${e}__`)))) return true;
      c = jsClasses.get(c)?.parent;
    }
    return false;
  };
  const jsClassMethod = (o, n) => {
    let c = o !== null && typeof o === "object" && !Array.isArray(o) ? o.__class : undefined;
    while (typeof c === "string") {
      const k = jsClasses.get(c);
      if (!k) return undefined;
      // (Its prototype, where a program has one: what's put there counts.)
      const put = k.proto && Object.prototype.hasOwnProperty.call(k.proto, n) ? k.proto[n] : undefined;
      if (typeof put === "function") return put[jsThisKey] ?? ((_, ...args) => put(...args));
      if (Object.prototype.hasOwnProperty.call(k.methods, n)) return k.methods[n];
      c = k.parent;
    }
    return undefined;
  };
  const jsDateCall = (rec, n, args) => {
    if (!jsDateMethods.has(n)) throw new Error("TypeError: date." + n + " is not a function");
    const d = new Date(rec.time);
    if (n === "toString") return jsDateText(d);
    if (n === "toTimeString") return d.toTimeString().replace(/ \([^)]*\)$/, "");
    if (n === "toGMTString") return d.toUTCString();
    const given = args.map((a) => (isJsDate(a) ? a.time : a === null ? undefined : isJsNull(a) ? null : a));
    let r;
    try {
      r = d[n](...given);
    } catch (e) {
      throw new Error(e instanceof RangeError ? "RangeError: " + e.message : String(e));
    }
    rec.time = d.getTime();
    return r === null ? { __js: "null" } : r;
  };
  const jsNum = (v) => (isJsNull(v) ? 0 : v === null || v === undefined ? NaN : isJsDate(v) ? v.time : typeof v === "object" && !Array.isArray(v) ? jsNumOf(v) : Number(v));
  // What an object's own methods of these names, or its class's, make of it:
  // the first that gives a plain value.
  const jsOwnPrimitive = (v, names) => {
    for (const n of names) {
      const own = Object.prototype.hasOwnProperty.call(v, n) ? v[n] : undefined;
      const m = typeof own === "function" ? () => jsCallWith(own, v, []) : own === undefined ? jsClassMethod(v, n) : undefined;
      if (m === undefined) continue;
      const made = m(v);
      if (made === null || made === undefined || typeof made !== "object") return [made];
    }
    return null;
  };
  const jsNumOf = (v) => { const p = jsOwnPrimitive(v, ["valueOf"]); return p ? jsNum(p[0]) : v.$exception ? NaN : Number(v instanceof Date ? v : NaN); };
  const jsStr = (v) => {
    if (isJsNull(v)) return "null";
    if (isJsDate(v)) return jsDateText(new Date(v.time));
    if (v === null || v === undefined) return "undefined";
    if (Array.isArray(v)) return v.map((x) => (jsEmpty(x) ? "" : jsStr(x))).join(",");
    if (v.$exception) return jsErrorText(...jsErrorParts(String(v.message)));
    if (jsExtends(v, "JsError__")) return jsErrorText(jsStr(v.name), jsStr(v.message));
    if (typeof v === "object") { const p = jsOwnPrimitive(v, ["toString", "valueOf"]); return p ? jsStr(p[0]) : "[object Object]"; }
    return String(v);
  };
  // A match as `exec` gives it: its groups (undefined as null), with
  // `index`, `input` and `groups` as named fields beside them.
  const jsMatchList = (m) => {
    const fix = (g) => (g === undefined ? null : g);
    const items = Array.from(m, fix);
    items.index = m.index;
    items.input = m.input;
    items.groups = m.groups === undefined ? null : Object.fromEntries(Object.entries(m.groups).map(([k, v]) => [k, fix(v)]));
    return items;
  };
  // `a === b`: lists and records by identity (nil is null or undefined here).
  const jsSame = (a, b) => a === b || ((a === null || a === undefined) && (b === null || b === undefined)) || (isJsNull(a) && isJsNull(b));
  const jsPlain = (v) => typeof v === "string" || typeof v === "number" || typeof v === "boolean";
  const jsLike = (a, b) => {
    if (jsEmpty(a) || jsEmpty(b)) return jsEmpty(a) && jsEmpty(b);
    if (jsPlain(a) && jsPlain(b)) return typeof a === typeof b ? a === b : jsNum(a) === jsNum(b);
    if (!jsPlain(a) && !jsPlain(b)) return a === b;
    return jsPlain(a) ? jsLike(a, jsStr(b)) : jsLike(jsStr(a), b);
  };
  const jsm = {
    same: jsSame,
    // A function with fields of its own: a class with its statics.
    withFields: (f, own) => { for (const [k, v] of Object.entries(own)) jsm.set(f, k, v); return f; },
    like: jsLike,
    typeof: (v) => (v === null || v === undefined ? "undefined" : typeof v === "object" ? (v.$unique ? "symbol" : "object") : typeof v),
    truthy: (v) => jsTruthy(v),
    nullValue: () => ({ __js: "null" }),
    get: (o, k) => {
      if (o === null || o === undefined) throw new Error("Cannot read properties of undefined (reading '" + jsStr(k) + "')");
      if (isJsNull(o)) throw new Error("Cannot read properties of null (reading '" + jsStr(k) + "')");
      // A value's prototype: a port never changes one, so an empty record.
      // (One it holds as its own key, an object with no prototype's: that.)
      if (jsStr(k) === "__proto__") return Object.prototype.hasOwnProperty.call(o, "__proto__") ? o["__proto__"] : {};
      // A caught error's `name`; it has no `code` of its own.
      if (o.$exception) return jsStr(k) === "name" ? jsErrorParts(String(o.message))[0] : o[jsStr(k)] ?? null;
      // A date's methods, read as values (`d.getTime`, then called).
      if (isJsDate(o)) {
        const n = jsStr(k);
        return jsDateMethods.has(n) ? (...args) => jsDateCall(o, n, args) : null;
      }
      if ((o instanceof Set || o instanceof Map) && jsStr(k) === "size") return o.size;
      // A regular expression's `source`, `flags`, `global`, `lastIndex`...
      if (o instanceof RegExp) {
        const v = o[jsStr(k)];
        return v === undefined || typeof v === "function" ? null : v;
      }
      if (typeof o === "string" || Array.isArray(o)) {
        const n = typeof k === "number" ? k : jsStr(k);
        const v = o[n];
        // A built-in method read as a value keeps what it was read from.
        if (typeof v === "function" && n !== "constructor" && !Object.prototype.hasOwnProperty.call(o, n)) return (...args) => jsm.method(o, n, args);
        return v === undefined ? null : v;
      }
      // A function's own field (`f.cache`, a class's static), or its length.
      if (typeof o === "function") {
        const n = jsStr(k);
        return n === "length" || Object.prototype.propertyIsEnumerable.call(o, n) ? o[n] : null;
      }
      if ((typeof o === "number" || typeof o === "boolean") && k === "toString") return (...args) => jsm.method(o, k, args);
      if (typeof o === "object") {
        const key = jsStr(k);
        if (Object.prototype.hasOwnProperty.call(o, key)) return o[key];
        // A method of its class, read as a value: it keeps the object.
        const m = jsClassMethod(o, key);
        if (m !== undefined) return (...args) => m(o, ...args);
        // An object of a Damn class: what a getter gives, or a method.
        const proto = Object.getPrototypeOf(o);
        if (proto && proto !== Object.prototype && key !== "constructor" && Object.prototype.hasOwnProperty.call(proto, key)) {
          const v = o[key];
          return typeof v === "function" ? (...args) => o[key](...args) : v ?? null;
        }
        return null;
      }
      return null;
    },
    set: (o, k, v) => {
      if (Array.isArray(o)) {
        const i = typeof k === "number" ? k : Number(jsStr(k));
        // (A named field, as `tokens.links = {}`: beside the items, as in JavaScript.)
        if (!(Number.isInteger(i) && i >= 0)) o[jsStr(k)] = v;
        else {
          while (o.length < i) o.push(null);
          o[i] = v;
        }
      } else if (o !== null && typeof o === "object" && !isJsNull(o)) {
        // (`__proto__` is a key like the others, as on the other targets.)
        if (jsStr(k) === "__proto__") Object.defineProperty(o, "__proto__", { value: v, writable: true, enumerable: true, configurable: true });
        else o[jsStr(k)] = v;
      } else if (typeof o === "function") {
        Reflect.defineProperty(o, jsStr(k), { value: v, writable: true, enumerable: true, configurable: true });
      } else {
        throw new Error("Cannot set properties of " + (isJsNull(o) ? "null" : "undefined") + " (setting '" + jsStr(k) + "')");
      }
      return v;
    },
    isArray: (x) => Array.isArray(x),
    array: (n) => new Array(Math.max(0, jsNum(n))).fill(null),
    setLength: (xs, n) => {
      const len = Math.max(0, jsNum(n));
      while (xs.length < len) xs.push(null);
      xs.length = len;
      return n;
    },
    keys: (o) => Object.keys(o).filter(Array.isArray(o) ? (k) => o[k] !== null && o[k] !== undefined : (k) => k !== "__class"),
    filter: (xs, f) => xs.filter((x, i) => jsTruthy(f(x, i, xs))),
    every: (xs, f) => xs.every((x, i) => jsTruthy(f(x, i, xs))),
    find: (xs, f) => {
      const v = xs.find((x, i) => jsTruthy(f(x, i, xs)));
      return v === undefined ? null : v;
    },
    findIndex: (xs, f) => xs.findIndex((x, i) => jsTruthy(f(x, i, xs))),
    some: (xs, f) => xs.some((x, i) => jsTruthy(f(x, i, xs))),
    forEach: (xs, f) => (xs.forEach((x, i) => f(x, i, xs)), null),
    sort: (xs, f) => {
      // Damn's nil is JavaScript's null here: undefined goes last, uncompared.
      const set = xs.filter((x) => x !== null && x !== undefined);
      const empty = xs.length - set.length;
      set.sort(f === null || f === undefined ? undefined : (a, b) => jsNum(f(a, b)) || 0);
      xs.length = 0;
      xs.push(...set);
      for (let i = 0; i < empty; i++) xs.push(null);
      return xs;
    },
    push: (xs, ...items) => xs.push(...items),
    indexOf: (t, x, from) => {
      const f = from === null || from === undefined ? 0 : jsNum(from);
      if (Array.isArray(t)) {
        const start = f < 0 ? Math.max(0, t.length + f) : f;
        for (let i = start; i < t.length; i++) if (jsSame(t[i], x)) return i;
        return -1;
      }
      return jsStr(t).indexOf(jsStr(x), f);
    },
    extname: (p) => {
      const s = jsStr(p).replace(/\/+$/, "");
      const base = s.slice(s.lastIndexOf("/") + 1);
      const i = base.lastIndexOf(".");
      return i > 0 && base !== ".." ? base.slice(i) : "";
    },
    lastIndexOf: (t, x, from) => {
      if (Array.isArray(t)) {
        let i = from === null || from === undefined ? t.length - 1 : Math.trunc(jsNum(from)) || 0;
        if (i < 0) i += t.length;
        for (i = Math.min(i, t.length - 1); i >= 0; i--) if (jsSame(t[i], x)) return i;
        return -1;
      }
      return jsStr(t).lastIndexOf(jsStr(x), from === null || from === undefined ? undefined : jsNum(from));
    },
    substr: (t, a, n) => jsStr(t).substr(jsNum(a), n === null || n === undefined ? undefined : jsNum(n)),
    slice: (t, a, b) => (Array.isArray(t) ? t : jsStr(t)).slice(a === null || a === undefined ? undefined : jsNum(a), b === null || b === undefined ? undefined : jsNum(b)),
    instanceOf: (v, name) => v !== null && typeof v === "object" && !Array.isArray(v) && typeof v.__class === "string" && jsPlainClass(v.__class) === jsStr(name),
    // `class B extends A`: B's methods and its parent, for what an object
    // of B doesn't have itself.
    defineClass: (name, parent, methods) => {
      // (Another package's class of that name keeps it.)
      for (let n = 2, plain = name; jsClasses.has(name); n++) name = plain + "#" + n;
      jsClasses.set(name, { parent, methods, proto: null });
      return name;
    },
    // `C.prototype` as a value: C's methods, which what's put there joins
    // (`proto.date = function () {...}`).
    prototype: (name) => {
      const k = jsClasses.get(name);
      if (!k) return {};
      return (k.proto ??= Object.fromEntries(Object.entries(k.methods).filter(([m]) => !/^__[gs]et_/.test(m)).map(([m, f]) => [m, jsm.thisFunction(f)])));
    },
    isA: (v, name) => {
      let c = v !== null && typeof v === "object" && !Array.isArray(v) ? v.__class : undefined;
      while (typeof c === "string") {
        if (jsPlainClass(c) === name) return true;
        c = jsClasses.get(c)?.parent;
      }
      return false;
    },
    bit: (a, op, b) => {
      const [x, y] = [jsNum(a), jsNum(b)];
      switch (op) {
        case "|": return x | y;
        case "&": return x & y;
        case "^": return x ^ y;
        case "<<": return x << y;
        case ">>": return x >> y;
        case ">>>": return x >>> y;
      }
      throw new Error("no bit operator `" + op + "`");
    },
    nullish: (v) => jsEmpty(v),
    str: jsStr,
    // `v.toString()`: an object's own toString when it has one.
    toString: (v) => (v !== null && typeof v === "object" && !Array.isArray(v) && !isJsNull(v) && Object.prototype.hasOwnProperty.call(v, "toString") && typeof v.toString === "function" ? v.toString() : jsStr(v)),
    number: jsNum,
    add: (a, b) => {
      // (An object with a `valueOf` of its own or its class's: what that gives.)
      const plain = (v) => { const p = v !== null && typeof v === "object" && !Array.isArray(v) && !isJsNull(v) && !isJsDate(v) ? jsOwnPrimitive(v, ["valueOf", "toString"]) : null; return p ? p[0] : v; };
      if (typeof a === "object") a = plain(a);
      if (typeof b === "object") b = plain(b);
      const texty = (v) => typeof v === "string" || (v !== null && typeof v === "object" && !isJsNull(v));
      return texty(a) || texty(b) ? jsStr(a) + jsStr(b) : jsNum(a) + jsNum(b);
    },
    div: (a, b) => jsNum(a) / jsNum(b),
    sub: (a, b) => jsNum(a) - jsNum(b),
    mul: (a, b) => jsNum(a) * jsNum(b),
    compare: (a, op, b) => {
      const [x, y] = typeof a === "string" && typeof b === "string" ? [a, b] : [jsNum(a), jsNum(b)];
      switch (op) {
        case "<": return x < y;
        case ">": return x > y;
        case "<=": return x <= y;
        case ">=": return x >= y;
      }
      throw new Error("no comparison `" + op + "`");
    },
    mod: (a, b) => jsNum(a) % jsNum(b),
    parseFloat: (v) => parseFloat(jsStr(v)),
    isFinite: (v) => Number.isFinite(jsNum(v)),
    isNaN: (v) => Number.isNaN(jsNum(v)),
    round: (v) => Math.floor(jsNum(v) + 0.5),
    exec: (pattern, flags, text) => {
      const m = new RegExp(jsStr(pattern), jsStr(flags).replace(/[gy]/g, "")).exec(jsStr(text));
      return m ? jsMatchList(m) : null;
    },
    invoke: (f, args) => {
      if (typeof f !== "function") throw new Error("TypeError: " + jsStr(f) + " is not a function");
      return f(...args);
    },
    // A ported `function` that reads `this`: `f(this, ...args)` becomes a
    // function called without one, which keeps f for a call that gives one.
    thisFunction: (f) => {
      const g = (...args) => f(null, ...args);
      g[jsThisKey] = f;
      Object.defineProperty(g, "length", { value: Math.max(f.length - 1, 0) });
      return g;
    },
    // `f.call(self, a)`, `f.apply(self, list)`; `o.f(a)` (callField).
    callWith: (f, self, args) => jsCallWith(f, self, args),
    callField: (o, k, args) => jsCallWith(jsm.get(o, k), o, args),
    // `function () { ... arguments ... }` and `(...rest) => ...`: f takes all
    // it's given as one list. `n` is how many parameters it names (its length).
    variadic: (f, n) => Object.defineProperty((...args) => f(args), "length", { value: n }),
    construct: (f, args) => {
      if (typeof f !== "function") throw new Error("TypeError: " + jsStr(f) + " is not a constructor");
      // A constructor that returns nothing gives a new object, as new does.
      const made = f(...args);
      return (made !== null && typeof made === "object") || typeof made === "function" ? made : {};
    },
    regexState: () => ({ lastIndex: 0, index: 0 }),
    // `new Date(...)`, `Date.now()`, `Date.UTC(...)`, `Date.parse(text)`.
    date: (args) => {
      const given = args.map((a) => (isJsDate(a) ? a.time : a === null ? undefined : isJsNull(a) ? null : a));
      return { __js: "date", time: (args.length === 1 && isJsDate(args[0]) ? new Date(args[0].time) : new Date(...given)).getTime() };
    },
    dateNow: () => Date.now(),
    dateUTC: (args) => Date.UTC(...args.map((a) => (a === null ? undefined : isJsNull(a) ? null : a))),
    dateParse: (text) => Date.parse(jsStr(text)),
    execFrom: (state, pattern, flags, text) => {
      const re = new RegExp(jsStr(pattern), jsStr(flags));
      re.lastIndex = jsNum(state.lastIndex);
      const m = re.exec(jsStr(text));
      state.lastIndex = re.lastIndex;
      if (!m) return null;
      state.index = m.index;
      return jsMatchList(m);
    },
    replace: (text, pattern, flags, replacement) =>
      // (An object with its own `replace`, as `edit(re).replace(/x/, y)`: that.)
      text !== null && typeof text === "object" && typeof text.replace === "function" && Object.getPrototypeOf(text) === Object.prototype
        ? jsCallWith(text.replace, text, [jsm.regex(pattern, flags), replacement]) :
      jsStr(text).replace(new RegExp(jsStr(pattern), jsStr(flags).replace(/y/g, "")), jsStr(replacement)),
    toFixed: (x, digits) => jsNum(x).toFixed(jsNum(digits) || 0),
    parseInt: (text, radix) => parseInt(jsStr(text), radix === null || radix === undefined ? undefined : jsNum(radix)),
    numberIsFinite: (v) => Number.isFinite(v),
    numberIsNaN: (v) => Number.isNaN(v),
    numberIsInteger: (v) => Number.isInteger(v),
    trunc: (v) => Math.trunc(jsNum(v)),
    floor: (v) => Math.floor(jsNum(v)),
    ceil: (v) => Math.ceil(jsNum(v)),
    sign: (v) => Math.sign(jsNum(v)),
    // `v instanceof Array` and JavaScript's other own classes. A port's
    // `new TypeError(m)` is an exception: any one is an Error.
    builtInstanceOf: (v, name) => {
      if (v === null || v === undefined || isJsNull(v)) return false;
      switch (name) {
        case "Array": return Array.isArray(v);
        case "Object": return typeof v === "object" || typeof v === "function";
        case "Function": return typeof v === "function";
        case "Error": return v instanceof Error || v.$exception === true || jsExtends(v, "JsError__");
        case "TypeError": case "RangeError": case "SyntaxError": case "ReferenceError": case "EvalError": case "URIError":
          return v instanceof globalThis[name] || (v.$exception === true && String(v.message).startsWith(name + ":")) || jsExtends(v, `Js${name}__`);
        case "String": case "Number": case "Boolean": return false;
        case "Date": return isJsDate(v);
        default: return typeof globalThis[name] === "function" && v instanceof globalThis[name];
      }
    },
    // Whether o has a function of its own under the key (`o.toString !== Object.prototype.toString`).
    ownFunction: (o, k) => o !== null && typeof o === "object" && !Array.isArray(o) && !isJsNull(o) && Object.prototype.hasOwnProperty.call(o, k) && typeof o[k] === "function",
    // `Object.assign(target, a, b)`: their own fields onto target.
    assign: (target, sources) => {
      for (const s of sources) {
        if (s === null || s === undefined || isJsNull(s) || typeof s !== "object") continue;
        for (const k of Object.keys(s)) if (k !== "__class") { if (k === "__proto__") setAt(target, k, s[k]); else target[k] = s[k]; }
      }
      return target;
    },
    // `Object.prototype.toString.call(v)`: "[object Array]".
    typeTag: (v) => isJsDate(v) ? "[object Date]" : Object.prototype.toString.call(v === undefined ? null : v),
    // `xs.reduce(f, start)` (start is [] when not given) and `reduceRight`.
    reduce: (xs, f, start, right) => {
      if (!Array.isArray(xs)) throw new Error("TypeError: " + jsStr(xs) + ".reduce is not a function");
      const g = (acc, x, i, all) => f(acc, x, i, all);
      return start.length ? (right ? xs.reduceRight(g, start[0]) : xs.reduce(g, start[0])) : right ? xs.reduceRight(g) : xs.reduce(g);
    },
    join: (xs, sep) => xs.map((x) => (jsEmpty(x) ? "" : jsStr(x))).join(sep === null || sep === undefined ? "," : jsStr(sep)),
    split: (text, sep) => jsStr(text).split(jsStr(sep)),
    map: (xs, f) => xs.map((x, i) => f(x, i, xs)),
    charCodeAt: (text, i) => jsStr(text).charCodeAt(jsNum(i)),
    substring: (text, a, b) => jsStr(text).substring(jsNum(a), b === null || b === undefined ? undefined : jsNum(b)),
    // A built-in method of text or a list, as JavaScript has it (`includes`, `padStart`, `splice`...).
    // `text.matchAll(re)`: its matches, each a record of its groups (`0`,
    // `1`...) with `index`, `input` and `length`, gone through by `next()`
    // or a `for ... of`.
    matchAll: (text, re) => {
      if (!(re instanceof RegExp) || !re.flags.includes("g")) throw new Error("TypeError: String.prototype.matchAll called with a non-global RegExp argument");
      const items = [...jsStr(text).matchAll(re)].map((m) => {
        const o = {};
        m.forEach((g, i) => { o[i] = g === undefined ? null : g; });
        o.length = m.length;
        o.index = m.index;
        o.input = m.input;
        return o;
      });
      return { [jsMatchesKey]: { items, at: 0 } };
    },
    method: (t, name, args) => {
      const n = jsStr(name);
      if (t && t[jsMatchesKey] && n === "next") {
        const it = t[jsMatchesKey];
        return it.at < it.items.length ? { value: it.items[it.at++], done: false } : { value: null, done: true };
      }
      const own = jsClassMethod(t, n);
      if (own !== undefined) return own(t, ...args);
      // `n.toString(16)`, `flag.toString()`: any value's.
      if (n === "toString" && t !== null && t !== undefined && (typeof t !== "object" || Array.isArray(t) || t.$exception)) return typeof t === "number" && args.length > 0 && args[0] !== null ? t.toString(Number(args[0])) : jsStr(t);
      // An object's own function (`obj.replace(a, b)` on `{replace: ...}`).
      if (t !== null && typeof t === "object" && !Array.isArray(t) && Object.getPrototypeOf(t) === Object.prototype && Object.prototype.hasOwnProperty.call(t, n) && typeof t[n] === "function") return jsCallWith(t[n], t, args);
      if (typeof t === "function" && Object.prototype.propertyIsEnumerable.call(t, n)) return jsCallWith(t[n], t, args);
      if (Array.isArray(t) && args.length === 0 && (n === "entries" || n === "keys" || n === "values")) return Array.from(t[n]());
      if (isJsDate(t)) return jsDateCall(t, n, args);
      if (n === "toString" && t !== null && typeof t === "object" && Object.getPrototypeOf(t) === Object.prototype) return jsStr(t);
      if (n === "localeCompare") { const [a, b] = [jsStr(t), jsStr(args[0])]; return a < b ? -1 : a > b ? 1 : 0; }
      // A port's `new Set()` and `new Map()`: JavaScript's own.
      if (t instanceof Set || t instanceof Map) {
        const f = t[n];
        if (typeof f !== "function") throw new Error("TypeError: " + n + " is not a function");
        const given = args.map((a) => (a === null ? undefined : typeof a === "function" && n === "forEach" ? (...xs) => a(...xs.map((x) => (x === undefined ? null : x))) : a));
        const r = f.apply(t, given);
        if (n === "keys" || n === "values" || n === "entries") return Array.from(r);
        return r === undefined ? null : r === t ? t : r;
      }
      // A typed array's `set`: another list's numbers written over its own.
      if (n === "set" && Array.isArray(t)) {
        const at = Math.trunc(Number(args[1] ?? 0)) || 0, from = Array.from(args[0]);
        if (at < 0 || at + from.length > t.length) throw new Error("RangeError: offset is out of bounds");
        from.forEach((x, i) => { t[at + i] = x; });
        return null;
      }
      const f = typeof t === "string" || Array.isArray(t) || t instanceof RegExp ? t[n] : undefined;
      if (typeof f !== "function") throw new Error("TypeError: " + n + " is not a function");
      // Groups that took no part are nil; a replacement function gets them so too.
      const nil = (x) => (x === undefined ? null : x);
      // (What a list keeps or looks for is the value itself.)
      if (Array.isArray(t)) {
        if (n === "push" || n === "unshift" || n === "concat") return t[n](...args);
        if (n === "splice" && args.length > 2) return t.splice(...args);
        if (n === "fill") return t.fill(args[0], args[1] ?? undefined, args[2] ?? undefined);
      }
      // nil is JavaScript's undefined (a missing argument), js.nullValue() its null.
      const given = args.map((a) => (a === null ? undefined : isJsNull(a) ? null : typeof a === "function" ? (...xs) => a(...xs.map(nil)) : a));
      const r = f.apply(t, given);
      if (Array.isArray(r) && (n === "match" || n === "exec" || n === "split")) {
        // (A match keeps its `index`, `input` and `groups`, as named fields beside its items.)
        return r.index !== undefined ? jsMatchList(r) : Array.from(r, nil);
      }
      return r === undefined ? null : r === null && n !== "match" && n !== "exec" ? { __js: "null" } : r;
    },
    regex: (pattern, flags) => new RegExp(jsStr(pattern), flags === null || flags === undefined ? "" : jsStr(flags)),
    // `{...a, b: 1}`: the parts' keys in order (nothing from undefined or null).
    merge: (parts) => {
      const out = {};
      for (const p of parts) {
        if (p === null || p === undefined || isJsNull(p)) continue;
        if (typeof p === "string") { [...p].forEach((c, i) => { out[i] = c; }); continue; }
        if (typeof p === "object") putKeys(out, p);
      }
      return out;
    },
    // `key in object`, `object.hasOwnProperty(key)`.
    deleteKey: (o, k) => {
      if (o === null || o === undefined) throw new Error("TypeError: Cannot convert undefined or null to object (deleting '" + jsStr(k) + "')");
      if (typeof o !== "object") return true;
      if (Array.isArray(o)) {
        const i = jsStr(k);
        if (/^(0|[1-9][0-9]*)$/.test(i) && Number(i) < o.length) o[Number(i)] = null;
        return true;
      }
      return delete o[jsStr(k)];
    },
    hasKey: (o, k) => {
      if (typeof o === "string") return Object.prototype.hasOwnProperty.call(o, jsStr(k));
      if (o === null || o === undefined || isJsNull(o) || typeof o !== "object") throw new Error("TypeError: Cannot use 'in' operator to search for '" + jsStr(k) + "' in " + jsStr(o));
      // (A list's place with nothing in it is a hole, as `[ , 'x']` has.)
      if (Array.isArray(o) && jsStr(k) !== "length" && (o[jsStr(k)] === null || o[jsStr(k)] === undefined)) return false;
      return Object.prototype.hasOwnProperty.call(o, jsStr(k));
    },
    // What `for ... of` goes through: a list's items, text's characters.
    iterate: (v) => {
      if (Array.isArray(v) || typeof v === "string" || v instanceof Set || v instanceof Map) return [...v];
      if (v && v[jsMatchesKey]) { const it = v[jsMatchesKey]; const rest = it.items.slice(it.at); it.at = it.items.length; return rest; }
      throw new Error("TypeError: " + jsStr(v) + " is not iterable");
    },
    // `Array.from(x, f)`: a list, a text's characters, a collection's
    // items, or `length` places of an array-like record; through f if given.
    arrayFrom: (x, f) => {
      const items = x !== null && typeof x === "object" && !Array.isArray(x) && !(x instanceof Set || x instanceof Map)
        ? Array.from({ length: Number(x.length) || 0 }, (_, i) => (x[i] === undefined ? null : x[i]))
        : [...x];
      return f === null || f === undefined ? items : items.map((v, i) => { const r = f(v, i); return r === undefined ? null : r; });
    },
    fromCharCode: (codes) => String.fromCharCode(...codes.map((c) => Number(c))),
    fromCodePoint: (codes) => String.fromCodePoint(...codes.map((c) => Number(c))),
    encodeUri: (s, component) => (component ? encodeURIComponent(s) : encodeURI(s)),
    fillRandom: (xs, from, to) => {
      const n = xs.length, a = from == null ? 0 : Math.max(0, Math.min(n, Math.trunc(Number(from)))), b = to == null ? n : Math.max(a, Math.min(n, Math.trunc(Number(to))));
      const bytes = new Uint8Array(b - a);
      for (let at = 0; at < bytes.length; at += 65536) globalThis.crypto.getRandomValues(bytes.subarray(at, Math.min(bytes.length, at + 65536)));
      for (let i = 0; i < bytes.length; i++) xs[a + i] = bytes[i];
      return xs;
    },
    clz32: (x) => Math.clz32(Number(x)),
    // `new TypeError(message)`: an error that keeps its name, and takes
    // fields of its own (`err.code = "E_ARG"`).
    error: (name, message) => ({ __class: `Js${name}__`, name, message: message === null || message === undefined ? "" : jsStr(message), stack: "" }),
    radix: (x, r) => (typeof x === "number" && r !== null && r !== undefined ? x.toString(Number(r)) : jsStr(x)),
    // `new Uint8Array(n)` or of a list: a list of numbers (n zeros).
    typedArray: (x) => {
      if (typeof x !== "number") return x === null || x === undefined ? [] : Array.from(x, (v) => Number(v));
      if (!(x >= 0) || x > 4294967295 || x !== Math.trunc(x)) throw new RangeError("Invalid typed array length: " + x);
      return new Array(x).fill(0);
    },
    collection: (kind, items) => {
      const init = items === null || items === undefined ? undefined : items instanceof Set || items instanceof Map ? items : [...items];
      return kind === "set" ? new Set(init) : new Map(init);
    },
    search: (text, pattern, flags) => jsStr(text).search(new RegExp(jsStr(pattern), jsStr(flags).replace(/[gy]/g, ""))),
  };
  const jsreflect = {
    get: (o, k) => member(o, k), set: (o, k, v) => { o[k] = v; return true; }, has: (o, k) => k in o,
    ownKeys: (o) => Reflect.ownKeys(o), deleteProperty: (o, k) => delete o[k],
  };
  let crypto = null;
  // SHA-256 and HMAC-SHA-256 without Node (a browser): the same answers.
  const utf8 = (s) => new TextEncoder().encode(String(s));
  function sha256Bytes(bytes) {
    const K = [0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
      0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
      0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
      0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2];
    const H = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    const len = bytes.length, total = ((len + 9 + 63) >> 6) << 6, m = new Uint8Array(total);
    m.set(bytes); m[len] = 0x80;
    const dv = new DataView(m.buffer);
    dv.setUint32(total - 4, (len * 8) >>> 0); dv.setUint32(total - 8, Math.floor(len / 0x20000000));
    const w = new Uint32Array(64), r = (x, n) => (x >>> n) | (x << (32 - n));
    for (let o = 0; o < total; o += 64) {
      for (let i = 0; i < 16; i++) w[i] = dv.getUint32(o + i * 4);
      for (let i = 16; i < 64; i++) {
        const s0 = r(w[i - 15], 7) ^ r(w[i - 15], 18) ^ (w[i - 15] >>> 3), s1 = r(w[i - 2], 17) ^ r(w[i - 2], 19) ^ (w[i - 2] >>> 10);
        w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
      }
      let [a, b, c, d, e, f, g, h] = H;
      for (let i = 0; i < 64; i++) {
        const t1 = (h + (r(e, 6) ^ r(e, 11) ^ r(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) >>> 0;
        const t2 = ((r(a, 2) ^ r(a, 13) ^ r(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) >>> 0;
        h = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0;
      }
      [a, b, c, d, e, f, g, h].forEach((v, i) => { H[i] = (H[i] + v) >>> 0; });
    }
    const out = new Uint8Array(32);
    H.forEach((v, i) => new DataView(out.buffer).setUint32(i * 4, v));
    return out;
  }
  function hmacBytes(key, msg) {
    let k = utf8(key);
    if (k.length > 64) k = sha256Bytes(k);
    const pad = (x) => { const b = new Uint8Array(64); b.set(k); return b.map((v) => v ^ x); };
    const m = utf8(msg), inner = new Uint8Array(64 + m.length);
    inner.set(pad(0x36)); inner.set(m, 64);
    const outer = new Uint8Array(96);
    outer.set(pad(0x5c)); outer.set(sha256Bytes(inner), 64);
    return sha256Bytes(outer);
  }
  const hex = (b) => Array.from(b, (v) => v.toString(16).padStart(2, "0")).join("");
  const b64urlBytes = (b) => btoa(String.fromCharCode(...b)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  const hash = (alg, s) => {
    if (!nodeFs && alg === "sha256") return hex(sha256Bytes(utf8(s)));
    needNode("hashing (" + alg + ")"); crypto = crypto || nodeRequire("crypto"); return crypto.createHash(alg).update(String(s)).digest("hex");
  };
  const hmac = (key, msg, enc) => {
    if (!nodeFs) { const b = hmacBytes(key, msg); return enc === "base64url" ? b64urlBytes(b) : hex(b); }
    crypto = crypto || nodeRequire("crypto"); return crypto.createHmac("sha256", String(key)).update(String(msg)).digest(enc || "hex");
  };
  const b64url = (s) => (nodeFs ? Buffer.from(s).toString("base64url") : b64urlBytes(utf8(s)));
  const fromB64url = (p) => {
    if (nodeFs) return Buffer.from(p, "base64url").toString();
    const b = atob(p.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(p.length / 4) * 4, "="));
    return new TextDecoder().decode(Uint8Array.from(b, (c) => c.charCodeAt(0)));
  };
  // Sign-in helpers. Everything here lives in memory for the run.
  const sessions = new Map(), roles = new Map(), perms = new Map(), apiKeys = new Map(), tenants = new Map();
  let idCount = 0;
  const newId = (p) => p + "_" + (++idCount).toString(36) + Math.random().toString(36).slice(2, 8);
  const setOf = (m, k) => { if (!m.has(k)) m.set(k, new Set()); return m.get(k); };
  const auth = {
    sha256: (s) => hash("sha256", s), md5: (s) => hash("md5", s),
    hashPassword: (s) => hash("sha256", s), verifyPassword: (s, h) => hash("sha256", s) === h,
    jwtSign: (secret, payload) => {
      const head = b64url(JSON.stringify({ alg: "HS256", typ: "JWT" }));
      const body = b64url(typeof payload === "string" ? payload : JSON.stringify(payload));
      return head + "." + body + "." + hmac(secret, head + "." + body, "base64url");
    },
    jwtVerify: (secret, token) => {
      const parts = String(token).split(".");
      return parts.length === 3 && hmac(secret, parts[0] + "." + parts[1], "base64url") === parts[2];
    },
    jwtDecode: (token) => { const p = String(token).split(".")[1]; return p ? fromB64url(p) : null; },
    createSession: (user) => { const id = newId("session"); sessions.set(id, user); return id; },
    getSession: (id) => sessions.get(id) ?? null,
    destroySession: (id) => sessions.delete(id),
    grantRole: (u, r) => { setOf(roles, u).add(r); return true; },
    revokeRole: (u, r) => setOf(roles, u).delete(r),
    hasRole: (u, r) => setOf(roles, u).has(r),
    setRoles: (u, ...rs) => { roles.set(u, new Set(rs.flat())); return true; },
    grantPermission: (u, p) => { setOf(perms, u).add(p); return true; },
    revokePermission: (u, p) => setOf(perms, u).delete(p),
    checkPermission: (u, p) => setOf(perms, u).has(p),
    checkAccess: (u, p) => setOf(perms, u).has(p) || [...setOf(roles, u)].some((r) => setOf(perms, r).has(p)),
    setPermissions: (u, ...ps) => { perms.set(u, new Set(ps.flat())); return true; },
    hasScope: (scopes, s) => String(scopes).split(/[ ,]+/).includes(s),
    generateApiKey: (owner) => { const k = newId("key"); apiKeys.set(k, owner ?? null); return k; },
    validateApiKey: (k) => apiKeys.has(k),
    createTenant: (name) => { const id = newId("tenant"); tenants.set(id, name); return id; },
    getTenant: (id) => tenants.get(id) ?? null,
    listTenants: () => [...tenants.keys()],
    tenantContext: (id) => (tenants.has(id) ? id : null),
  };
  // Strings are text (UTF-8 when encoded). Decoding bytes that aren't text
  // (hexDecode of a hash, say) gives a string of byte values, which the
  // encoders then write back as those same bytes.
  const binary = new Set();
  const bytesOf = (s) => (binary.has(s) ? Uint8Array.from(s, (c) => c.charCodeAt(0)) : new TextEncoder().encode(String(s)));
  const fromBytes = (bytes) => {
    try { return new TextDecoder("utf-8", { fatal: true }).decode(bytes); } catch {
      const s = String.fromCharCode(...bytes);
      if (binary.size > 10000) binary.clear();
      binary.add(s);
      return s;
    }
  };
  const toB64 = (bytes) => (isNode ? Buffer.from(bytes).toString("base64") : btoa(String.fromCharCode(...bytes)));
  const fromB64 = (s) => {
    const clean = String(s).replace(/-/g, "+").replace(/_/g, "/");
    if (!/^[A-Za-z0-9+/]*={0,2}$/.test(clean)) return null;
    return isNode ? new Uint8Array(Buffer.from(clean, "base64")) : Uint8Array.from(atob(clean.padEnd(Math.ceil(clean.length / 4) * 4, "=")), (c) => c.charCodeAt(0));
  };
  Object.assign(string, { sha256: auth.sha256, md5: auth.md5,
    hmac: (data, key, enc) => {
      const e = enc ?? "hex";
      if (e !== "hex" && e !== "base64" && e !== "base64url") panic("string.hmac gives hex, base64 or base64url, not " + show(e, undefined, true));
      return hmac(key, data, e);
    },
    hexEncode: (s) => [...bytesOf(s)].map((b) => b.toString(16).padStart(2, "0")).join(""),
    hexDecode: (s) => (/^([0-9a-fA-F]{2})*$/.test(String(s)) ? fromBytes(new Uint8Array((String(s).match(/../g) || []).map((h) => parseInt(h, 16)))) : null),
    base64Encode: (s) => toB64(bytesOf(s)),
    base64Decode: (s) => { const b = fromB64(s); return b ? fromBytes(b) : null; },
    base64urlEncode: (s) => toB64(bytesOf(s)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""),
    base64urlDecode: (s) => { const b = fromB64(s); return b ? fromBytes(b) : null; },
    pbkdf2: (password, salt, iterations) => { needNode("hashing"); crypto = crypto || nodeRequire("crypto"); return crypto.pbkdf2Sync(String(password), String(salt), iterations ?? 100000, 32, "sha256").toString("hex"); },
    toBytes: (s) => Array.from(bytesOf(s)),
    fromBytes: (xs) => { try { return new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(xs, (x) => x & 255)); } catch { return null; } },
    uuid: () => (globalThis.crypto && globalThis.crypto.randomUUID ? globalThis.crypto.randomUUID() : (nodeRequire ? nodeRequire("crypto").randomUUID() : panic("no random source"))) });
  for (const k of ["sha256", "md5", "base64Encode", "base64Decode", "base64urlEncode", "base64urlDecode", "hexEncode", "hexDecode", "hmac", "uuid", "toBytes", "fromBytes"]) stringMethods[k] = string[k];

  // HTTP, made synchronous like the native target by running the request in a
  // child Node process. A failed request gives "" and a note on stderr.
  // An address with what can't be in one encoded ("/houses/Oak Lane"), as url.safe does.
  const jsMatchesKey = Symbol("matches");
  // What a this-function (js.thisFunction) wraps; `f` called with `self` as its `this`.
  const jsThisKey = Symbol("this");
  const jsCallWith = (f, self, args) => {
    if (typeof f !== "function") throw new Error("TypeError: " + jsStr(f) + " is not a function");
    return f[jsThisKey] ? f[jsThisKey](self, ...args) : f(...args);
  };
  const httpSafe = (a) => String(a).replace(/%(?![0-9A-Fa-f]{2})|[^A-Za-z0-9\-._~\/?#:@&=+$,;!'()*\[\]%]/gu, (c) => encodeURIComponent(c));
  // A request's body: a list of numbers is bytes (sent as they are, as
  // application/octet-stream unless a type is given); anything else is text.
  const isByteList = (b) => Array.isArray(b) && b.every((x) => typeof x === "number" || typeof x === "bigint");
  const httpHeaders = (headers, body) => {
    const h = {};
    for (const [k, v] of Object.entries(headers || {})) h[k] = String(v);
    if (body != null && !Object.keys(h).some((k) => k.toLowerCase() === "content-type")) {
      h["content-type"] = isByteList(body) ? "application/octet-stream" : "text/plain; charset=utf-8";
    }
    return h;
  };
  // For a helper process: the body as base64 (bytes) or text.
  // (An empty body is none: fetch refuses any body with a GET.)
  const bodyWire = (b) => (b == null || b === "" ? null : isByteList(b) ? { b64: Buffer.from(Uint8Array.from(b, (x) => Number(x) & 255)).toString("base64") } : { text: String(b) });
  const bodyOut = (b) => (b == null || b === "" ? undefined : isByteList(b) ? Uint8Array.from(b, (x) => Number(x) & 255) : String(b));
  // http.download's loop (a helper process runs it for the waiting form):
  // the body goes in `path.part` until it's whole, then takes the file's
  // name; `path.part.tag` keeps its ETag so a later run carries on only
  // when the server's file is the same one. A dropped connection or a 5xx
  // (or 429) is tried again after 1, 2, 4... seconds, from the bytes saved.
  async function downloadLoop(url, path, headers, retries, fs) {
    const part = path + ".part", tagFile = path + ".part.tag";
    const fresh = () => { for (const f of [part, tagFile]) { try { fs.unlinkSync(f); } catch {} } };
    let tag = null;
    try { tag = fs.readFileSync(tagFile, "utf8").trim() || null; } catch {}
    if (!tag) fresh();
    let tries = 0, restarted = false, last = "";
    for (;;) {
      let have = 0;
      try { have = fs.statSync(part).size; } catch {}
      const h = { ...headers };
      if (have > 0) { h.range = "bytes=" + have + "-"; if (tag) h["if-range"] = tag; }
      let r = null;
      try { r = await fetch(url, { headers: h }); } catch (e) { last = String(e && e.cause ? e.cause.message || e.cause : e); }
      const again = r == null || r.status >= 500 || r.status === 429;
      if (again && tries < retries) { tries++; await new Promise((ok) => setTimeout(ok, Math.min(30, 2 ** (tries - 1)) * 1000)); continue; }
      if (r == null) throw new Error(last);
      const hs = [...r.headers].map(([k, v]) => [String(k).toLowerCase(), v]);
      if (r.status === 416 && !restarted) { restarted = true; fresh(); tag = null; continue; }
      if (r.status !== 200 && r.status !== 206) { fresh(); return { status: r.status, headers: hs, size: 0 }; }
      // A 200 to a request that asked to carry on: the whole file again.
      if (r.status === 200 && have > 0) fresh();
      if (have === 0 || r.status === 200) {
        const t = r.headers.get("etag") || r.headers.get("last-modified");
        if (t) { fs.writeFileSync(tagFile, t); tag = t; }
      }
      const fd = fs.openSync(part, "a");
      try {
        const reader = r.body.getReader();
        for (;;) { const { done, value } = await reader.read(); if (done) break; fs.writeSync(fd, value); }
      } catch (e) {
        fs.closeSync(fd);
        last = String(e && e.cause ? e.cause.message || e.cause : e);
        if (tries < retries) { tries++; await new Promise((ok) => setTimeout(ok, Math.min(30, 2 ** (tries - 1)) * 1000)); continue; }
        throw new Error(last);
      }
      fs.closeSync(fd);
      fs.renameSync(part, path);
      try { fs.unlinkSync(tagFile); } catch {}
      return { status: 200, headers: hs, size: fs.statSync(path).size };
    }
  }
  const downloadOpts = (o) => ({ headers: httpHeaders(o && o.headers, null), retries: o && o.retries != null ? Math.max(0, Number(o.retries)) : 3 });
  // In a page: the file, fetched again from where it stopped, is offered
  // as a download named after the path's last part.
  async function downloadInPage(url, path, o) {
    const { headers, retries } = downloadOpts(o);
    const chunks = [];
    let have = 0, tries = 0, tag = null;
    for (;;) {
      const h = { ...headers };
      if (have > 0) { h.range = "bytes=" + have + "-"; if (tag) h["if-range"] = tag; }
      let r = null;
      try { r = await fetch(url, { headers: h }); } catch {}
      if ((r == null || r.status >= 500 || r.status === 429) && tries < retries) { tries++; await new Promise((ok) => setTimeout(ok, Math.min(30, 2 ** (tries - 1)) * 1000)); continue; }
      if (r == null) return null;
      const hs = [...r.headers].map(([k, v]) => [String(k).toLowerCase(), v]);
      if (r.status !== 200 && r.status !== 206) return httpReplyOf(r.status, hs, { size: 0 });
      if (r.status === 200) { chunks.length = 0; have = 0; tag = r.headers.get("etag") || r.headers.get("last-modified"); }
      try {
        const reader = r.body.getReader();
        for (;;) { const { done, value } = await reader.read(); if (done) break; chunks.push(value); have += value.length; }
      } catch {
        if (tries < retries) { tries++; continue; }
        return null;
      }
      share.file(String(path).split(/[\/\\]/).pop(), [].concat(...chunks.map((c) => Array.from(c))));
      return httpReplyOf(200, hs, { size: have });
    }
  }
  const httpReplyOf = (status, hs, more) => ({ status, headers: Object.fromEntries(hs), ...more });
  // A call that waits for its answer runs in a worker thread kept for the
  // next ones, so a server's connection is used again. Nil: it failed.
  let httpWorker = null;
  function httpThread() {
    const { port, flag } = require("worker_threads").workerData;
    const reply = (m, moved) => { port.postMessage(m, moved); Atomics.store(flag, 0, 1); Atomics.notify(flag, 0); };
    port.on("message", ([method, url, body, headers, redirect]) => {
      fetch(url, { method, body: body == null ? undefined : body.b64 != null ? Buffer.from(body.b64, "base64") : body.text, headers: headers ?? undefined, redirect })
        .then(async (r) => { const b = await r.arrayBuffer(); reply({ status: r.status, headers: [...r.headers], body: new Uint8Array(b) }, [b]); })
        .catch((e) => reply({ error: String(e && e.cause ? e.cause.message || e.cause : e) }));
    });
  }
  function httpCall(method, url, body, headers, redirect) {
    let r;
    try { r = threadCall(httpWorker ??= threadOf(httpThread), [method, httpSafe(url), bodyWire(body), httpHeaders(headers, body), redirect]); } catch (e) { r = { error: e.message }; }
    if (r && !r.error) return r;
    writeErr("http " + method + " " + url + " failed: " + String((r && r.error) || "no answer").trim() + "\n");
    return null;
  }
  function httpSync(method, url, body, headers) {
    needNode("http");
    // Packages reach devices through addresses like `__ble__/scan`; the
    // native target bridges those, this one can't.
    const dev = String(url).match(/^__([a-z]+)__\//);
    if (dev) panic(dev[1].toUpperCase() + " devices can't be reached from the JavaScript target; use --target native");
    const r = httpCall(method, url, body, headers, "follow");
    return r && new TextDecoder().decode(r.body);
  }
  // http.fetch: the whole reply, {status, headers, body}, whatever its
  // status (a 404 too); nil only when no reply came.
  const httpReply = (status, hs, body, bytes) => ({ status, headers: Object.fromEntries([...hs].map(([k, v]) => [String(k).toLowerCase(), v])), body, bytes });
  // The reply's bytes: as they came, and as text (UTF-8).
  const replyOf = (status, hs, buf) => httpReply(status, hs, new TextDecoder().decode(buf), Array.from(buf));
  function httpFetchSync(method, url, body, headers) {
    needNode("http");
    const r = httpCall(String(method).toUpperCase(), url, body, headers, "manual");
    return r && replyOf(r.status, r.headers, r.body);
  }
  // `http.*` in an async func: fetch, while other work goes on. The same
  // replies as httpSync (a failed request gives nil and a note on stderr).
  async function httpAsync(name, a) {
    if (name === "download") {
      try {
        if (typeof window !== "undefined" || !isNode) return await downloadInPage(httpSafe(a[0]), String(a[1]), a[2]);
        const { headers, retries } = downloadOpts(a[2]);
        const r = await downloadLoop(httpSafe(a[0]), String(a[1]), headers, retries, nodeFs);
        return httpReplyOf(r.status, r.headers, { size: r.size });
      } catch (e) {
        writeErr("http GET " + a[0] + " failed: " + String(e && e.message ? e.message : e) + "\n");
        return null;
      }
    }
    if (name === "fetch") {
      const [method, url, body, headers] = [String(a[0]).toUpperCase(), a[1], a[2], a[3]];
      try {
        // "assets:/about.html" in a Worker: a file it was deployed with.
        const own = workerEnv && workerEnv.ASSETS && /^assets:/.test(String(url));
        const get = own ? (u, o) => workerEnv.ASSETS.fetch(new Request(u, o)) : globalThis.__elyWorker ? (u, o) => fetch(u, { ...o, ...workerAsIs }) : fetch;
        const r = await get(httpSafe(own ? "https://assets.local/" + String(url).slice(7).replace(/^\/+/, "") : url), { method, body: bodyOut(body), headers: httpHeaders(headers, body), redirect: typeof window === "undefined" ? "manual" : "follow" });
        return replyOf(r.status, r.headers, new Uint8Array(await r.arrayBuffer()));
      } catch (e) {
        writeErr("http " + method + " " + url + " failed: " + String(e && e.cause ? e.cause.message || e.cause : e) + "\n");
        return null;
      }
    }
    const [method, url, body, headers] = name === "request" ? [String(a[0]).toUpperCase(), a[1], a[2], a[3]]
      : name === "get" || name === "delete" ? [name.toUpperCase(), a[0], null, a[1]] : [name.toUpperCase(), a[0], a[1], a[2]];
    try {
      const r = await fetch(httpSafe(url), { method, body: bodyOut(body), headers: httpHeaders(headers, body) });
      return await r.text();
    } catch (e) {
      writeErr("http " + method + " " + url + " failed: " + String(e && e.cause ? e.cause.message || e.cause : e) + "\n");
      return null;
    }
  }
  const transport = {
    get: (u, h) => httpSync("GET", u, null, h), post: (u, b, h) => httpSync("POST", u, b, h),
    put: (u, b, h) => httpSync("PUT", u, b, h), delete: (u, h) => httpSync("DELETE", u, null, h),
    patch: (u, b, h) => httpSync("PATCH", u, b, h),
  };
  // http.download, waiting: a helper process runs the loop.
  function httpDownloadSync(url, path, o) {
    needNode("http");
    const cp = nodeRequire("child_process");
    const { headers, retries } = downloadOpts(o);
    const script = "const [u,p,h,n]=JSON.parse(process.argv[1]);(" + downloadLoop.toString() + ")(u,p,h,n,require('fs')).then(r=>process.stdout.write(JSON.stringify(r)),e=>{process.stderr.write(String(e&&e.message?e.message:e));process.exit(3)})";
    try {
      const r = JSON.parse(cp.execFileSync(process.execPath, ["-e", script, JSON.stringify([httpSafe(url), String(path), headers, retries])], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }));
      return httpReplyOf(r.status, r.headers, { size: r.size });
    } catch (e) {
      writeErr("http GET " + url + " failed: " + String(e.stderr || e.message).trim() + "\n");
      return null;
    }
  }
  const http = { request: (m, u, b, h) => httpSync(String(m).toUpperCase(), u, b, h), fetch: httpFetchSync, download: httpDownloadSync, get: transport.get, post: transport.post };

  // A computer is on its own network already; an ESP32 joins one (--target arduino).
  const wifi = { connect: () => true, connected: () => true };

  // mqtt (damn-rt/src/mqtt.rs): MQTT 3.1.1 at QoS 0, made synchronous by
  // running each call in a child Node process (so each call connects).
  // `mqttChild` runs there on its own: it reads its job from argv and
  // writes the result as JSON.
  function mqttChild() {
    const [op, broker, topic, message, retain, wait, qos] = JSON.parse(process.argv[1]);
    const net = require("net"), tls = require("tls");
    const secure = broker.startsWith("mqtts://");
    let rest = broker.replace(/^mqtts?:\/\//, "").replace(/\/+$/, ""), login = null;
    const at = rest.lastIndexOf("@");
    if (at >= 0) { const l = rest.slice(0, at), c = l.indexOf(":"); login = c >= 0 ? [l.slice(0, c), l.slice(c + 1)] : [l, ""]; rest = rest.slice(at + 1); }
    const colon = rest.lastIndexOf(":"), host = colon >= 0 ? rest.slice(0, colon) : rest, port = colon >= 0 ? +rest.slice(colon + 1) : secure ? 8883 : 1883;
    const str = (s) => { const b = Buffer.from(s, "utf8"), l = Buffer.alloc(2); l.writeUInt16BE(b.length); return Buffer.concat([l, b]); };
    const packet = (first, body) => { const len = []; let n = body.length; do { let b = n % 128; n = Math.floor(n / 128); if (n > 0) b |= 0x80; len.push(b); } while (n > 0); return Buffer.concat([Buffer.from([first, ...len]), body]); };
    const id = (n) => { const b = Buffer.alloc(2); b.writeUInt16BE(n); return b; };
    const matches = (f, t) => { const a = f.split("/"), b = t.split("/"); for (let i = 0; ; i++) { if (a[i] === "#") return true; if (a[i] === undefined && b[i] === undefined) return true; if (a[i] === undefined || b[i] === undefined) return false; if (a[i] !== "+" && a[i] !== b[i]) return false; } };
    const done = (v) => { process.stdout.write(JSON.stringify(v)); process.exit(0); };
    const fail = (e) => { process.stderr.write(String(e)); process.exit(3); };
    // mqtts://: TLS, checked against Node's roots and ELYSIUM_CA_FILE's certificate.
    const caFile = process.env.ELYSIUM_CA_FILE;
    let ca;
    if (secure && caFile) {
      try { ca = [...tls.rootCertificates, require("fs").readFileSync(caFile, "utf8")]; } catch (e) { fail("can't read the certificate in ELYSIUM_CA_FILE (" + caFile + "): " + e.message); }
    }
    const s = secure ? tls.connect({ host, port, servername: net.isIP(host) ? undefined : host, ca }) : net.connect(port, host);
    s.setNoDelay(true);
    s.setTimeout(10000, () => fail("the broker didn't answer"));
    s.on("error", (e) => fail(e.message));
    s.on("close", () => fail("the broker closed the connection"));
    s.on(secure ? "secureConnect" : "connect", () => {
      const client = "elysium-" + process.pid + "-" + Date.now() % 1000000;
      s.write(packet(0x10, Buffer.concat([str("MQTT"), Buffer.from([4, 0x02 | (login ? 0xc0 : 0), 0, 0]), str(client), ...(login ? [str(login[0]), str(login[1])] : [])])));
    });
    let buf = Buffer.alloc(0), got = null, timer = null;
    const send = (first, again) => {
      clearTimeout(timer);
      s.write(first);
      timer = setTimeout(() => {
        s.write(again);
        timer = setTimeout(() => fail("the broker didn't confirm the message (QoS " + qos + ")"), 3000);
      }, 3000);
    };
    s.on("data", (d) => {
      buf = Buffer.concat([buf, d]);
      for (;;) {
        let len = 0, shift = 0, i = 1;
        for (; i < buf.length && i < 5; i++) { len |= (buf[i] & 0x7f) << shift; shift += 7; if (!(buf[i] & 0x80)) break; }
        if (i >= buf.length || buf.length < i + 1 + len) return;
        const first = buf[0], body = buf.subarray(i + 1, i + 1 + len);
        buf = buf.subarray(i + 1 + len);
        if (first === 0x20) {
          if (body[1] === 4 || body[1] === 5) fail("the broker refused the user and password");
          if (body[1] !== 0) fail("the broker refused the connection (code " + body[1] + ")");
          s.setTimeout(0);
          if (op === "publish" && qos > 0) {
            // QoS 1: the broker gives the packet number back in a PUBACK.
            // QoS 2: in a PUBREC, then a PUBREL from here gets a PUBCOMP.
            // Without an answer in 3 seconds, a packet is sent once more
            // (a PUBLISH marked DUP).
            const p = (again) => packet(0x30 | (qos << 1) | (retain ? 1 : 0) | (again ? 8 : 0), Buffer.concat([str(topic), id(1), Buffer.from(message, "utf8")]));
            send(p(false), p(true));
          } else if (op === "publish") {
            s.end(Buffer.concat([packet(0x30 | (retain ? 1 : 0), Buffer.concat([str(topic), Buffer.from(message, "utf8")])), Buffer.from([0xe0, 0])]), () => done(true));
          } else {
            s.write(packet(0x82, Buffer.concat([id(1), str(topic), Buffer.from([0])])));
            setTimeout(() => done(got), wait);
          }
        } else if ((first === 0x40 || first === 0x70) && op === "publish" && body.readUInt16BE(0) === 1) {
          clearTimeout(timer);
          s.end(Buffer.from([0xe0, 0]), () => done(true));
        } else if (first === 0x50 && qos === 2 && op === "publish" && body.readUInt16BE(0) === 1) {
          const release = packet(0x62, id(1));
          send(release, release);
        } else if ((first & 0xf0) === 0x30 && op === "receive") {
          const n = body.readUInt16BE(0), name = body.subarray(2, 2 + n).toString("utf8"), skip = 2 + n + (first & 0x06 ? 2 : 0);
          if (matches(topic, name)) done(body.subarray(skip).toString("utf8"));
        }
      }
    });
  }
  function mqttSync(op, broker, topic, message, retain, wait, qos) {
    needNode("mqtt");
    const cp = nodeRequire("child_process");
    try {
      const out = cp.execFileSync(process.execPath, ["-e", "(" + mqttChild.toString() + ")()", JSON.stringify([op, String(broker), String(topic), message == null ? "" : String(message), retain === true, wait, qos == null ? 0 : Number(qos)])], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
      return JSON.parse(out);
    } catch (e) {
      writeErr("mqtt " + op + (op === "publish" ? " to " : " from ") + broker + " failed: " + String(e.stderr || e.message).trim() + "\n");
      return op === "publish" ? false : null;
    }
  }
  const mqtt = {
    publish: (broker, topic, message, retain, qos) => {
      if (qos != null && qos !== 0 && qos !== 1 && qos !== 2) {
        writeErr("mqtt publish to " + broker + " failed: QoS " + qos + " isn't one (0, 1 or 2)\n");
        return false;
      }
      return mqttSync("publish", broker, topic, show(message), retain, 0, qos);
    },
    receive: (broker, topic, wait) => mqttSync("receive", broker, topic, null, false, wait == null ? 5000 : Math.max(0, Number(wait))),
  };

  // A worker thread running `main` (on its own: it only sees workerData), and
  // a call to it that waits for the answer.
  function threadOf(main) {
    const { port1, port2 } = new nodeThreads.MessageChannel();
    const flag = new Int32Array(new SharedArrayBuffer(4));
    const w = new nodeThreads.Worker("(" + main.toString() + ")()", { eval: true, workerData: { port: port2, flag }, transferList: [port2] });
    w.unref();
    return { port: port1, flag };
  }
  function threadCall(thread, message) {
    Atomics.store(thread.flag, 0, 0);
    thread.port.postMessage(message);
    Atomics.wait(thread.flag, 0, 0);
    const m = nodeThreads.receiveMessageOnPort(thread.port);
    return m ? m.message : null;
  }
  // tcp: connections kept in a worker thread; each call waits there for its
  // answer (Atomics.wait), as the native target's calls do.
  let tcpWorker = null;
  function tcpThread() {
    const { workerData } = require("worker_threads");
    const net = require("net");
    const { port, flag } = workerData;
    const conns = new Map();
    let next = 1;
    const reply = (err, value) => { port.postMessage([err, value]); Atomics.store(flag, 0, 1); Atomics.notify(flag, 0); return true; };
    // What arrives on a connection (plain, or TLS over it) waits in chunks.
    const wire = (c, s) => {
      c.s = s;
      s.on("data", (d) => { c.chunks.push(d); if (c.waiting) c.waiting(); });
      s.on("end", () => { c.ended = true; if (c.waiting) c.waiting(); });
      s.on("error", (e) => { c.error = e.message; if (c.waiting) c.waiting(); });
    };
    // (Refused at each of a host's addresses, the error's message is empty.)
    const why = (e) => e.message || e.code || "it failed";
    // TLS over an open connection; `then` gets what went wrong, or nothing.
    const startTls = (c, o, wait, then) => {
      c.s.removeAllListeners("data"); c.s.removeAllListeners("end"); c.s.removeAllListeners("error");
      // A device's certificate is its own (self-signed): it isn't checked
      // against the web's authorities, unless `verify` asks (a public
      // server's, as wss:// is: the authorities and the host's name).
      const tls = require("tls");
      // (DAMN_CA_FILE adds an authority to trust, as natively.)
      const caFile = o.verify === true ? (process.env.DAMN_CA_FILE || process.env.ELYSIUM_CA_FILE) : null;
      const ca = caFile ? [...tls.rootCertificates, require("fs").readFileSync(caFile, "utf8")] : undefined;
      const t = tls.connect({ socket: c.s, cert: o.cert || undefined, key: o.key || undefined, servername: o.host || undefined, rejectUnauthorized: o.verify === true, ca });
      let done = false;
      const end = (e) => { if (done) return; done = true; clearTimeout(late); if (e) t.destroy(); else { c.tls = true; wire(c, t); } then(e); };
      const late = setTimeout(() => end("the other end didn't answer"), wait);
      t.once("secureConnect", () => end(null));
      t.on("error", (e) => end(why(e)));
    };
    // A new connection, wired as `c`; `then` gets what went wrong, or nothing.
    const connect = (c, address, wait, then) => {
      const colon = address.lastIndexOf(":");
      const unix = address.startsWith("unix:") ? address.slice(5) : null;
      const host = colon > 0 ? address.slice(0, colon).replace(/^\[|\]$/g, "") : address, p = colon > 0 ? Number(address.slice(colon + 1)) : NaN;
      if (unix == null && !(p > 0)) return then("an address is host:port or unix:/path");
      let done = false;
      const s = unix != null ? net.connect({ path: unix }) : net.connect(p, host);
      const end = (e) => { if (done) return; done = true; clearTimeout(timer); if (e) s.destroy(); else { if (unix == null) s.setNoDelay(true); wire(c, s); } then(e); };
      const timer = setTimeout(() => end("it didn't answer"), wait);
      s.on("error", (e) => end(why(e)));
      s.once("connect", () => end(null));
    };
    const fresh = () => ({ s: null, chunks: [], ended: false, error: null, waiting: null, state: "connecting" });
    port.on("message", ([op, a, b, tlsOptions]) => {
      if (op === "startTls") {
        const c = conns.get(a);
        if (!c || c.tls || c.error || c.ended) return reply(null, false);
        startTls(c, b || {}, 10000, (e) => { if (e) reply("tcp startTls failed: " + e, false); else reply(null, true); });
        return;
      }
      if (op === "connect") {
        const c = fresh();
        connect(c, String(a), b, (e) => {
          if (e) return reply("tcp connect to " + a + " failed: " + e, null);
          c.state = "open";
          const id = next++;
          conns.set(id, c);
          reply(null, id);
        });
      } else if (op === "open") {
        // The same without waiting: `opened` says how it went.
        const c = fresh(), id = next++;
        conns.set(id, c);
        const failed = (state, text) => { c.state = state; c.problem = text; c.ended = true; };
        connect(c, String(a), b, (e) => {
          if (e) return failed("unreachable", "tcp connect to " + a + " failed: " + e);
          if (!tlsOptions) { c.state = "open"; return; }
          startTls(c, tlsOptions, b, (e) => { if (e) failed("untrusted", "tcp startTls failed: " + e); else c.state = "open"; });
        });
        reply(null, id);
      } else if (op === "opened") {
        const c = conns.get(a), problem = c && c.problem;
        if (problem) c.problem = null;
        reply(problem || null, c ? c.state : "closed");
      } else if (op === "send") {
        const c = conns.get(a);
        if (!c || !c.s || c.error || c.ended) return reply(null, false);
        c.s.write(Buffer.from(b.map((x) => x & 255)), (e) => reply(null, !e));
      } else if (op === "receive") {
        const c = conns.get(a);
        if (!c) return reply(null, null);
        const give = () => {
          if (c.chunks.length) { const d = Buffer.concat(c.chunks); c.chunks = []; return reply(null, Array.from(d)); }
          if (c.ended) return reply(null, []);
          if (c.error) return reply("tcp receive failed: " + c.error, null);
          return false;
        };
        if (give()) return;
        const timer = setTimeout(() => { c.waiting = null; reply(null, null); }, b);
        c.waiting = () => { if (give()) { clearTimeout(timer); c.waiting = null; } };
      } else if (op === "close") {
        const c = conns.get(a);
        if (c) { if (c.s) c.s.destroy(); conns.delete(a); }
        reply(null, null);
      }
    });
  }
  function tcpCall(op, a, b, c) {
    if (!isNode || !nodeThreads) panic("tcp needs a computer: a page can't open a connection (run it natively or on Node)");
    const m = threadCall(tcpWorker ??= threadOf(tcpThread), [op, a, b, c]);
    const [err, value] = m || ["tcp " + op + " failed", null];
    if (err) writeErr(err + "\n");
    return value;
  }
  // serial: no ports here yet (a page can't open one; on Node, build it native).
  const serial = {
    open: (path) => { writeErr("serial.open " + path + ": serial ports need a native build here\n"); return null; },
    read: () => [],
    write: () => false,
    close: () => null,
    ports: () => [],
  };
  const tcpTls = (opts) => ({ cert: opts.cert == null ? null : String(opts.cert), key: opts.key == null ? null : String(opts.key), host: opts.host == null ? null : String(opts.host), verify: opts.verify === true });
  const tcp = {
    connect: (address, wait) => tcpCall("connect", String(address), wait == null ? 10000 : Math.max(1, Number(wait))),
    send: (conn, bytes) => tcpCall("send", conn, Array.from(bytes || [], Number)),
    receive: (conn, wait) => tcpCall("receive", conn, wait == null ? 10000 : Math.max(1, Number(wait))),
    startTls: (conn, opts) => tcpCall("startTls", conn, tcpTls(opts ?? {})) === true,
    open: (address, wait, opts) => tcpCall("open", String(address), wait == null ? 10000 : Math.max(1, Number(wait)), opts == null ? null : tcpTls(opts)),
    opened: (conn) => tcpCall("opened", conn),
    close: (conn) => { if (tcpWorker) tcpCall("close", conn); return null; },
  };

  // crypto: RSA keys and certificates, natively only for now.
  const cryptoNative = (f) => () => panic("crypto." + f + " is on the native target only for now (damn run --target native)");
  // Secure random bytes: the page's (or Node's) crypto.getRandomValues, 65536 at a time.
  const randomBytes = (n) => {
    if (!Number.isInteger(n) || n < 0 || n > 16777216) panic("crypto.randomBytes takes how many bytes, from 0 to 16777216, not " + show(n));
    const out = new Uint8Array(n);
    for (let at = 0; at < n; at += 65536) globalThis.crypto.getRandomValues(out.subarray(at, Math.min(n, at + 65536)));
    return [...out];
  };
  // crypto.verify: whether a signature is a public key's (SubjectPublicKeyInfo
  // bytes): "ES256" (its signature in DER, as WebAuthn gives it), "RS256" or
  // "EdDSA". Node's own crypto; a page's (Web Crypto) only answers later.
  const cryptoVerify = (alg, key, data, signature) => {
    const name = String(alg);
    if (!["ES256", "RS256", "EdDSA", "Ed25519"].includes(name)) { writeErr(`crypto.verify failed: there's no algorithm "${name}": give "ES256", "RS256" or "EdDSA"\n`); return false; }
    if (!isNode) { writeErr("crypto.verify failed: it isn't in a web page (check signatures on the server)\n"); return false; }
    try {
      const c = nodeRequire("crypto");
      const k = c.createPublicKey({ key: Buffer.from(key.map((b) => b & 255)), format: "der", type: "spki" });
      return c.verify(name === "EdDSA" || name === "Ed25519" ? null : "sha256", Buffer.from(data.map((b) => b & 255)), k, Buffer.from(signature.map((b) => b & 255)));
    } catch (e) {
      writeErr("crypto.verify failed: " + e.message + "\n");
      return false;
    }
  };
  const cryptoMod = { randomBytes, rsaKeys: cryptoNative("rsaKeys"), certificate: cryptoNative("certificate"), verify: cryptoVerify };

  // sqlite: node:sqlite's synchronous database (Node 22.5 and later).
  const sqliteDbs = new Map(), sqliteErrors = new Map();
  let sqliteNext = 1, sqliteMod = null;
  const sqliteParam = (v) => (v == null ? null : v === true ? 1 : v === false ? 0 : Array.isArray(v) ? Uint8Array.from(v, (x) => x & 255) : typeof v === "number" || typeof v === "bigint" ? v : show(v));
  const sqliteValue = (v) => (v instanceof ArrayBuffer ? Array.from(new Uint8Array(v)) : v instanceof Uint8Array ? Array.from(v) : typeof v === "bigint" ? Number(v) : v === undefined ? null : v);
  const sqliteWith = (id, f) => {
    sqliteErrors.delete(id);
    const d = sqliteDbs.get(id);
    if (!d) { sqliteErrors.set(id, "the database is closed"); return null; }
    try { return f(d); } catch (e) { sqliteErrors.set(id, String(e && e.message || e).replace(/^.*?: /, (m) => (m.startsWith("SQLITE_") ? "" : m))); return null; }
  };
  // Each database's statements, kept by their text (the last 200 used):
  // preparing one takes longer than running it.
  const sqliteKept = new Map();
  // Node 22 names a kept `SELECT *`'s columns as they were before the table
  // changed (by this program or another), once: there, those aren't kept.
  let sqliteStale = null;
  const sqliteIsStale = () => {
    const d = new sqliteMod.DatabaseSync(":memory:");
    try {
      d.exec("CREATE TABLE t (a); INSERT INTO t VALUES (1)");
      const s = d.prepare("SELECT * FROM t");
      s.all();
      d.exec("ALTER TABLE t ADD COLUMN b");
      return !("b" in s.all()[0]);
    } catch { return true; } finally { d.close(); }
  };
  const sqlitePrepare = (id, d, text) => {
    const kept = sqliteKept.get(id), sql = String(text);
    // (A durable object's database on Cloudflare, which keeps its own.)
    if (!kept || (sqliteStale && sql.includes("*"))) return d.prepare(sql);
    let s = kept.get(sql);
    if (s) kept.delete(sql);
    else {
      s = d.prepare(sql);
      if (kept.size >= 200) kept.delete(kept.keys().next().value);
    }
    kept.set(sql, s);
    return s;
  };
  const sqlite = {
    open: (path) => {
      if (!isNode) panic("sqlite needs a computer: a page has no database files (run it natively or on Node)");
      try {
        sqliteMod = sqliteMod || nodeRequire("node:sqlite");
        sqliteStale = sqliteStale ?? sqliteIsStale();
        const d = new sqliteMod.DatabaseSync(String(path));
        try { d.exec("PRAGMA busy_timeout = 5000"); } catch {}
        const id = sqliteNext++;
        sqliteDbs.set(id, d);
        sqliteKept.set(id, new Map());
        return id;
      } catch (e) { writeErr("sqlite: can't open " + path + ": " + String(e && e.message || e) + "\n"); return null; }
    },
    exec: (id, text) => sqliteWith(id, (d) => { d.exec(String(text)); return true; }) ?? false,
    run: (id, text, params) => sqliteWith(id, (d) => { const r = sqlitePrepare(id, d, text).run(...(params || []).map(sqliteParam)); return { changes: Number(r.changes), lastId: Number(r.lastInsertRowid) }; }),
    query: (id, text, params) => sqliteWith(id, (d) => sqlitePrepare(id, d, text).all(...(params || []).map(sqliteParam)).map((row) => { const o = {}; for (const k of Object.keys(row)) o[k] = sqliteValue(row[k]); return o; })),
    error: (id) => sqliteErrors.get(id) ?? "",
    close: (id) => { const d = sqliteDbs.get(id); sqliteKept.delete(id); if (d) { try { d.close(); } catch {} sqliteDbs.delete(id); } return null; },
  };

  // timer: a function later (after) or again and again (every), on
  // setTimeout/setInterval. In a page, the app draws again after each run,
  // as after an event, so a timer can change what it shows.
  let uiRedraw = null;
  const timers = new Map();
  let timerNext = 1;
  const timerRun = (f) => {
    try { f(); } catch (e) { report(e); }
    if (uiRedraw) uiRedraw();
  };
  // A file the page carries ("assets/oak.png"), named with its content's
  // hash (the build's globalThis.__elyV), so a rebuilt page never draws an
  // old copy from the browser's cache.
  const assetUrl = (p) => {
    const key = String(p).replace(/^\.\//, "");
    // (A picture made in the program: "data:image/png;base64,...".)
    if (key.startsWith("assets/data:")) return key.slice(7);
    const v = globalThis.__elyV && globalThis.__elyV[key];
    return v ? key + "?v=" + v : p;
  };
  // screen.capture: the page's elements copied with their computed styles
  // into an SVG <foreignObject>, drawn on a canvas at the screen's pixel
  // ratio (canvases and pictures as data URLs), and read back as a PNG.
  const pngBytes = (canvas) => new Promise((ok, no) => canvas.toBlob((b) => (b ? b.arrayBuffer().then((a) => ok(Array.from(new Uint8Array(a))), no) : no(new Error("no picture"))), "image/png"));
  async function screenShot() {
    if (typeof document === "undefined") throw new Error("there's no page");
    const root = document.body, w = document.documentElement.clientWidth, h = document.documentElement.clientHeight;
    const copy = root.cloneNode(true);
    const from = [root, ...root.querySelectorAll("*")], to = [copy, ...copy.querySelectorAll("*")];
    for (let i = 0; i < from.length; i++) {
      const a = from[i], b = to[i];
      if (a.matches && a.matches(".ely-dock, .ely-inspector, .ely-timebar, script, noscript")) { b.remove(); continue; }
      if (!(a instanceof Element)) continue;
      const style = getComputedStyle(a);
      let css = "";
      for (let k = 0; k < style.length; k++) css += style[k] + ":" + style.getPropertyValue(style[k]) + ";";
      b.setAttribute("style", css);
      if (a instanceof HTMLCanvasElement) {
        try { const img = document.createElement("img"); img.src = a.toDataURL(); img.setAttribute("style", css); b.replaceWith(img); } catch (_) {}
      } else if (a instanceof HTMLImageElement && a.complete && a.naturalWidth) {
        try { const c = document.createElement("canvas"); c.width = a.naturalWidth; c.height = a.naturalHeight; c.getContext("2d").drawImage(a, 0, 0); b.setAttribute("src", c.toDataURL()); } catch (_) {}
      } else if (a instanceof HTMLInputElement || a instanceof HTMLTextAreaElement) {
        b.setAttribute("value", a.value);
        if (a instanceof HTMLTextAreaElement) b.textContent = a.value;
      }
    }
    copy.style.margin = "0";
    const box = "<div xmlns=\"http://www.w3.org/1999/xhtml\" style=\"width:" + w + "px;height:" + h + "px;overflow:hidden\"><div style=\"transform:translate(" + -scrollX + "px," + -scrollY + "px)\">" + new XMLSerializer().serializeToString(copy) + "</div></div>";
    const svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"" + w + "\" height=\"" + h + "\"><foreignObject width=\"100%\" height=\"100%\">" + box + "</foreignObject></svg>";
    const img = new Image();
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    await img.decode();
    const ratio = window.devicePixelRatio || 1;
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
    const g = canvas.getContext("2d");
    g.scale(ratio, ratio);
    const back = getComputedStyle(root).backgroundColor, page = getComputedStyle(document.documentElement).backgroundColor;
    g.fillStyle = back && back !== "rgba(0, 0, 0, 0)" ? back : page && page !== "rgba(0, 0, 0, 0)" ? page : "#ffffff";
    g.fillRect(0, 0, w, h);
    g.drawImage(img, 0, 0, w, h);
    return pngBytes(canvas);
  }
  // screen.captureDisplay: getDisplayMedia, one frame of it, then the
  // capture stops (the browser's sharing bar goes away).
  async function displayShot() {
    if (typeof navigator === "undefined" || !navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) throw new Error("this browser can't capture a display");
    const stream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false });
    try {
      const video = document.createElement("video");
      video.muted = true;
      video.playsInline = true;
      video.srcObject = stream;
      await video.play();
      if (!video.videoWidth) await new Promise((ok) => video.addEventListener("resize", ok, { once: true }));
      const canvas = document.createElement("canvas");
      canvas.width = video.videoWidth;
      canvas.height = video.videoHeight;
      canvas.getContext("2d").drawImage(video, 0, 0);
      return await pngBytes(canvas);
    } finally {
      for (const t of stream.getTracks()) t.stop();
    }
  }
  // pagekey: a page's passkeys (navigator.credentials), for the passkey
  // module. The options come as JSON text with their bytes in base64url
  // (WebAuthn's JSON form), and the answer goes back the same way:
  // {ok: true, response} or {ok: false, problem}.
  const b64u = {
    bytes: (t) => { const s = atob(String(t).replace(/-/g, "+").replace(/_/g, "/") + "===".slice((String(t).length + 3) % 4)); const out = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; },
    text: (buf) => { const b = new Uint8Array(buf); let s = ""; for (const x of b) s += String.fromCharCode(x); return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""); },
  };
  const pagekeyAnswer = (cred) => {
    const r = cred.response, out = { id: cred.id, rawId: b64u.text(cred.rawId), type: cred.type, response: { clientDataJSON: b64u.text(r.clientDataJSON) } };
    if (r.attestationObject) out.response.attestationObject = b64u.text(r.attestationObject);
    if (r.authenticatorData) out.response.authenticatorData = b64u.text(r.authenticatorData);
    if (r.signature) out.response.signature = b64u.text(r.signature);
    if (r.userHandle) out.response.userHandle = b64u.text(r.userHandle);
    return out;
  };
  const pagekeyAsk = (make, text, done) => {
    let o;
    try { o = JSON.parse(String(text)); } catch (e) { timerRun(() => done(JSON.stringify({ ok: false, problem: "the options aren't JSON" }))); return null; }
    o.challenge = b64u.bytes(o.challenge);
    if (o.user && o.user.id) o.user.id = b64u.bytes(o.user.id);
    for (const list of [o.excludeCredentials, o.allowCredentials]) if (Array.isArray(list)) for (const c of list) c.id = b64u.bytes(c.id);
    if (Array.isArray(o.allowCredentials) && o.allowCredentials.length === 0) delete o.allowCredentials;
    const asked = make ? navigator.credentials.create({ publicKey: o }) : navigator.credentials.get({ publicKey: o });
    asked.then(
      (cred) => timerRun(() => done(JSON.stringify(cred ? { ok: true, response: pagekeyAnswer(cred) } : { ok: false, problem: "no passkey was given" }))),
      (e) => timerRun(() => done(JSON.stringify({ ok: false, problem: (e && e.name === "NotAllowedError" ? "the passkey was turned down, or the wait ran out" : String(e && e.message || e)) }))),
    );
    return null;
  };
  // apphost: a Mac app's host (the microphone module). Specs run without one.
  const apphost = { tell: () => 0 };
  // glyphs: text in the computer's fonts, for the image module: natively on Apple's systems only.
  const glyphs = { measure: () => null, draw: () => null };
  const pagekey = {
    available: () => !isNode && typeof navigator !== "undefined" && !!navigator.credentials && typeof PublicKeyCredential !== "undefined",
    create: (text, done) => pagekeyAsk(true, text, done),
    get: (text, done) => pagekeyAsk(false, text, done),
  };
  // pagesocket: a page's own WebSocket, which the websocket module uses in a
  // browser. Messages that come before listen are kept for it, and what's
  // sent before it opens goes once it does.
  const pageSockets = new Map();
  let pageSocketNext = 1;
  const pagesocket = {
    available: () => !isNode && typeof WebSocket !== "undefined",
    // Whether connectLater goes over it (a Dart program's does, too).
    later: () => !isNode && typeof WebSocket !== "undefined",
    open: (url) => {
      const id = pageSocketNext++;
      const p = { ws: null, early: [], queue: [], onMessage: null, onClose: null, closed: false };
      pageSockets.set(id, p);
      try {
        p.ws = new WebSocket(String(url));
      } catch (e) {
        p.closed = true;
        return id;
      }
      p.ws.binaryType = "arraybuffer";
      p.ws.onopen = () => { for (const m of p.queue) p.ws.send(m); p.queue = []; };
      p.ws.onmessage = (e) => {
        const text = typeof e.data === "string" ? e.data : new TextDecoder().decode(new Uint8Array(e.data));
        if (p.onMessage) timerRun(() => p.onMessage(text)); else p.early.push(text);
      };
      p.ws.onclose = () => {
        p.closed = true;
        if (p.onClose) { const f = p.onClose; p.onClose = null; timerRun(() => f()); }
      };
      return id;
    },
    listen: (id, onMessage, onClose) => {
      const p = pageSockets.get(id);
      if (!p) return null;
      p.onMessage = onMessage;
      p.onClose = onClose;
      const early = p.early;
      p.early = [];
      for (const m of early) timerRun(() => onMessage(m));
      if (p.closed && p.onClose) { const f = p.onClose; p.onClose = null; timerRun(() => f()); }
      return null;
    },
    send: (id, data) => {
      const p = pageSockets.get(id);
      if (!p || p.closed || !p.ws) return false;
      const m = Array.isArray(data) ? new Uint8Array(data.map((b) => Number(b) & 255)) : String(data);
      if (p.ws.readyState === 0) p.queue.push(m); else p.ws.send(m);
      return true;
    },
    state: (id) => {
      const p = pageSockets.get(id);
      if (!p || p.closed || !p.ws) return "closed";
      return p.ws.readyState === 0 ? "connecting" : p.ws.readyState === 1 ? "open" : "closed";
    },
    close: (id) => {
      const p = pageSockets.get(id);
      if (p && p.ws && !p.closed) p.ws.close(1000);
      return null;
    },
  };
  // The `after` timers waiting (for settle): when each is due, and its function.
  const timerWaiting = new Map();
  const timer = {
    after: (ms, f) => {
      const id = timerNext++;
      const wait = Math.max(0, Number(ms) || 0);
      const done = running();
      timerWaiting.set(id, { due: Date.now() + wait, f, done });
      timers.set(id, setTimeout(() => { timers.delete(id); timerWaiting.delete(id); timerRun(f); done(); }, wait));
      return id;
    },
    // The `after` timers waiting, run now in the order they're due (and the
    // ones they start); how many ran.
    settle: () => {
      let ran = 0;
      while (timerWaiting.size > 0 && ran < 100000) {
        let next = null;
        for (const [id, t] of timerWaiting) if (next === null || t.due < next[1].due) next = [id, t];
        timerWaiting.delete(next[0]);
        clearTimeout(timers.get(next[0]));
        timers.delete(next[0]);
        ran++;
        timerRun(next[1].f);
        next[1].done();
      }
      return ran;
    },
    every: (ms, f) => {
      const id = timerNext++;
      timers.set(id, setInterval(() => timerRun(f), Math.max(1, Number(ms) || 0)));
      return id;
    },
    cancel: (id) => {
      const t = timers.get(id);
      if (t !== undefined) { clearTimeout(t); clearInterval(t); timers.delete(id); }
      if (timerWaiting.has(id)) timerWaiting.get(id).done();
      timerWaiting.delete(id);
      return null;
    },
  };
  const setRedraw = (f) => { uiRedraw = f; };

  // nav: which screen an app shows, as a path, with a history to go back
  // through. On a page it's the address's hash ("#/house/3"), so a screen can
  // be linked to, reloaded and gone back from on any static host; elsewhere
  // (Node) a list.
  const navPage = typeof window !== "undefined" && typeof history !== "undefined" && typeof location !== "undefined";
  const navStack = ["/"];
  const navTidy = (p) => {
    let t = String(p == null ? "" : p).trim();
    if (t.startsWith("#")) t = t.slice(1);
    if (!t.startsWith("/")) t = "/" + t;
    return t.length > 1 ? t.replace(/\/+$/, "") : t;
  };
  // "/pricing#plans": a screen and a section of it (a view with anchor="plans");
  // "#plans": a section of this screen. (A "#/house/3" is the address's form of a path.)
  const navSplit = (p) => {
    let t = String(p == null ? "" : p).trim();
    if (t.startsWith("#/")) t = t.slice(1);
    const i = t.indexOf("#");
    if (i < 0) return { path: t, section: null };
    return { path: i === 0 ? null : t.slice(0, i), section: t.slice(i + 1) || null };
  };
  // The section to scroll to, {name, smooth}: kept until a view with that
  // anchor is drawn (a launch screen may come first), or the screen changes.
  // A page that opens at one jumps straight there.
  // damn.json's ui.browser.paths: the path is the address's own
  // (example.com/house/3, through the history API) and a section its hash
  // (example.com/#pricing); otherwise both are in the hash (#/house/3#plans).
  const navPathsMeta = navPage && typeof document !== "undefined" && typeof document.querySelector === "function" ? document.querySelector('meta[name="ely-paths"]') : null;
  const navPaths = !!navPathsMeta;
  // ui.browser.base ("/docs/"): the folder the site is served from; its
  // screens' paths are under it (example.com/docs/house/3 is "/house/3").
  // A page of a site in several languages (example.com/es/): its screens
  // are under its language's folder too.
  const navBase = (navPathsMeta && navPathsMeta.content && navPathsMeta.content !== "1" ? navPathsMeta.content.replace(/\/+$/, "") : "") + (navPaths && pageLanguage() ? "/" + pageLanguage() : "");
  const navUnder = (p) => (navBase && (p === navBase || p.startsWith(navBase + "/")) ? p.slice(navBase.length) || "/" : p);
  // (A language's page has <base href> at the site's root: its hash
  // addresses keep the page's own path.)
  const navAddress = (to, section) => (navPaths ? navBase : (pageLanguage() ? location.pathname + location.search : "") + "#") + to + (section ? "#" + section : "");
  const navHashSection = () => (navPaths ? decodeURI(location.hash || "").slice(1) || null : navSplit(decodeURI(location.hash || "")).section);
  // (The address's own is read when the UI first asks, not as the page
  // loads: a first draw that doesn't read the address is the same for all.)
  let navSeek = null;
  let navOpening = navPage;
  // Off the web, the section the address would hold (nav.section()).
  let navShown = null;
  const navDepth = () => (navPage && history.state && typeof history.state.elyDepth === "number" ? history.state.elyDepth : 0);
  if (navPage) window.addEventListener("popstate", () => { const s = navHashSection(); navSeek = s ? { name: s, smooth: true } : null; if (uiRedraw) uiRedraw(); });
  // "?a=1&b=two+words" as {a: "1", b: "two words"}.
  const navQueryOf = (q) => {
    const out = new Map();
    const dec = (x) => { try { return decodeURIComponent(x.replace(/\+/g, " ")); } catch { return x; } };
    for (const part of String(q || "").replace(/^\?/, "").split("&")) {
      if (!part) continue;
      const i = part.indexOf("=");
      out.set(dec(i < 0 ? part : part.slice(0, i)), dec(i < 0 ? "" : part.slice(i + 1)));
    }
    // (Names from an address are plain keys, `__proto__` too.)
    return Object.fromEntries(out);
  };
  // The parts of the route drawn last (nav.at).
  let navParams = {};
  const navNoQuery = (p) => { const i = String(p).indexOf("?"); return i < 0 ? p : String(p).slice(0, i) || "/"; };
  // An address with what can't be in one encoded (spaces, accents, quotes)
  // and what's already encoded left alone, so it's safe to do twice; the same
  // rule as std/url.dn's url.safe.
  const urlSafe = (a) => String(a).replace(/%(?![0-9A-Fa-f]{2})|[^A-Za-z0-9\-._~\/?#:@&=+$,;!'()*\[\]%]/gu, (c) => encodeURIComponent(c));
  // An address with a query record's keys and values encoded on (nil ones left out).
  const urlWith = (a, q) => {
    if (q == null) return String(a);
    const parts = [];
    for (const [k, v] of Object.entries(q)) if (v != null) parts.push(encodeURIComponent(k) + "=" + encodeURIComponent(typeof v === "string" ? v : show(v)));
    if (!parts.length) return String(a);
    let base = String(a), frag = "";
    const h = base.indexOf("#");
    if (h >= 0) { frag = base.slice(h); base = base.slice(0, h); }
    const sep = !base.includes("?") ? "?" : base.endsWith("?") || base.endsWith("&") ? "" : "&";
    return base + sep + parts.join("&") + frag;
  };
  // A path decoded once, for reading ("/houses/Oak%20Lane" is "/houses/Oak Lane").
  const navDecode = (p) => { try { return decodeURIComponent(p); } catch { return p; } };
  // The path as the address holds it (encoded), with its query.
  const navRaw = () => (navPaths ? navTidy(navUnder(location.pathname || "/")) : navPage ? navTidy(navSplit(location.hash || "#/").path ?? "/") : navStack[navStack.length - 1]);
  const navQueryPart = (p) => { const i = String(p).indexOf("?"); return i < 0 ? "" : String(p).slice(i + 1); };
  // ---------- popups that report back (RFC 0003) ----------
  const navReturns = new Set();
  let navLoopPort = 0;
  // Sign-in on a computer (RFC 0003, as OAuth's RFC 8252 asks of apps): the
  // system's browser goes to the provider, which sends it back to the
  // loopback return address; the app gives where it came back to.
  const navLoopback = async (url, query, o) => {
    const http = nodeRequire("http");
    if (!navLoopPort) navLoopPort = 49152 + Math.floor(Math.random() * 16383);
    const u = typeof url === "function" ? await url() : url;
    const q = Object.assign({}, query || {});
    if (q.state == null) q.state = navState();
    const state = String(q.state);
    const address = urlSafe(urlWith(String(u), q));
    return new Promise((resolve) => {
      let limit = null;
      const server = http.createServer((req, res) => {
        const u = new URL("http://127.0.0.1" + req.url);
        const back = { path: navDecode(u.pathname || "/"), query: navQueryOf(u.search) };
        const ours = !navReturns.size || [...navReturns].some((p) => back.path === p || back.path.startsWith(p.replace(/\/$/, "") + "/"));
        if (!ours) { res.writeHead(404); res.end(); return; }
        res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Connection": "close" });
        res.end('<!doctype html><meta charset="utf-8"><title>Done</title><body style="font:16px system-ui,sans-serif;padding:48px;text-align:center"><p>You can close this window and go back to the app.</p><script>window.close()</script>');
        finish(back.query.state !== state ? err("state differs") : ok(back));
      });
      const finish = (r) => { clearTimeout(limit); server.close(); resolve(r); };
      server.on("error", (e) => { clearTimeout(limit); resolve(err(e && e.code === "EADDRINUSE" ? "the return address's port is in use" : String(e && e.message || e))); });
      server.listen(navLoopPort, "127.0.0.1", () => {
        if (process.env.ELYSIUM_BROWSER === "print") process.stderr.write("open " + address + "\n");
        else {
          const cp = nodeRequire("child_process");
          const [cmd, args] = process.platform === "darwin" ? ["open", [address]] : process.platform === "win32" ? ["cmd", ["/c", "start", "", address]] : ["xdg-open", [address]];
          try { cp.spawn(cmd, args, { stdio: "ignore", detached: true }).unref(); } catch (_) {}
        }
      });
      limit = setTimeout(() => finish(err("timed out")), Math.max(1, typeof o.timeout === "number" ? o.timeout : 600) * 1000);
    });
  };
  let navSimulated = null;
  const navState = () => {
    const b = new Uint8Array(16);
    (globalThis.crypto && globalThis.crypto.getRandomValues ? globalThis.crypto : nodeRequire("crypto").webcrypto).getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
  };
  // Where a popup that came back to this app's origin is: its path and
  // query, decoded once (a hash site's query may be before or in the hash).
  const navCameBack = (href) => {
    const u = new URL(href);
    const query = navQueryOf(u.search);
    let path = navTidy(navUnder(u.pathname || "/"));
    if (!navPaths) {
      const h = navSplit(u.hash || "#/").path ?? "/";
      path = navTidy(navNoQuery(h));
      Object.assign(query, navQueryOf(navQueryPart(h)));
    }
    return { path: navDecode(path), query };
  };
  // {"cover": true} (or the text to show): the app is covered while the
  // popup is open, with Show it (the popup back in front) and Cancel.
  const navCover = (text, win, cancel) => {
    const el = document.createElement("div");
    el.className = "ely-popup-cover";
    el.setAttribute("role", "alertdialog");
    el.setAttribute("aria-modal", "true");
    el.style.cssText = "position:fixed;inset:0;z-index:2147483000;display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.45);font:inherit;";
    const box = document.createElement("div");
    box.style.cssText = "max-width:360px;margin:16px;padding:20px 24px;border-radius:var(--ely-radius,12px);background:var(--ely-background,#fff);color:var(--ely-text,#1c1b1f);box-shadow:0 8px 32px rgba(0,0,0,.3);display:flex;flex-direction:column;gap:16px;";
    const p = document.createElement("p");
    p.style.margin = "0";
    p.id = "ely-popup-cover-text";
    p.textContent = typeof text === "string" && text ? text : "This goes on in the other window.";
    el.setAttribute("aria-labelledby", p.id);
    const row = document.createElement("div");
    row.style.cssText = "display:flex;gap:8px;justify-content:flex-end;";
    const button = (label, filled, act) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.style.cssText = "font:inherit;padding:8px 16px;border-radius:999px;cursor:pointer;border:1px solid var(--ely-primary,#6750a4);" + (filled ? "background:var(--ely-primary,#6750a4);color:var(--ely-on-primary,#fff);" : "background:transparent;color:var(--ely-primary,#6750a4);");
      b.addEventListener("click", act);
      return b;
    };
    const cancelB = button("Cancel", false, cancel);
    const show = button("Show it", true, () => { try { win.focus(); } catch (_) {} });
    row.append(cancelB, show);
    box.append(p, row);
    el.append(box);
    // The keyboard stays on its two buttons; Escape cancels.
    el.addEventListener("keydown", (e) => {
      if (e.key === "Escape") { e.preventDefault(); cancel(); }
      else if (e.key === "Tab") { e.preventDefault(); (document.activeElement === show ? cancelB : show).focus(); }
    });
    const before = document.activeElement;
    document.body.append(el);
    show.focus();
    return () => { el.remove(); if (before && before.focus && before.isConnected) before.focus(); };
  };
  const navPopup = (url, query, opts) => {
    if (navSimulated) {
      const s = navSimulated;
      navSimulated = null;
      return Promise.resolve(s.v == null ? err("closed") : ok(s.v));
    }
    const o = opts || {};
    if (!navPage && isNode) return navLoopback(url, query, o);
    if (!navPage) return Promise.resolve(err("no sign-in browser here yet (a page's popup, or the computer's browser)"));
    const size = (v, d) => Math.max(200, Math.round(typeof v === "number" ? v : d));
    const w = Math.min(size(o.width, 500), screen.availWidth || 10000), h = Math.min(size(o.height, 600), screen.availHeight || 10000);
    const left = Math.max(0, Math.round((window.screenX || 0) + ((window.outerWidth || w) - w) / 2));
    const top = Math.max(0, Math.round((window.screenY || 0) + ((window.outerHeight || h) - h) / 2));
    // Opened now, while the click still counts, so the browser lets it.
    const win = window.open("about:blank", "_blank", "popup,width=" + w + ",height=" + h + ",left=" + left + ",top=" + top);
    if (!win) return Promise.resolve(err("blocked"));
    let state = null;
    const target = async () => {
      const u = typeof url === "function" ? await url() : url;
      const q = Object.assign({}, query || {});
      if (q.state == null) q.state = navState();
      state = String(q.state);
      return urlSafe(urlWith(String(u), q));
    };
    return new Promise((resolve) => {
      let done = false, uncover = null;
      const finish = (r) => {
        if (done) return;
        done = true;
        if (uncover) uncover();
        clearInterval(watch);
        clearTimeout(limit);
        window.removeEventListener("message", onReply);
        try { win.close(); } catch (_) {}
        resolve(r);
      };
      const onReply = (e) => {
        if (e.origin === location.origin && e.source === win && e.data && "$elyReply" in e.data) finish(ok(e.data.$elyReply));
      };
      window.addEventListener("message", onReply);
      if (o.cover === true || (typeof o.cover === "string" && o.cover)) uncover = navCover(o.cover, win, () => finish(err("closed")));
      target().then((address) => { try { win.location.href = address; } catch (_) { finish(err("blocked")); } }, () => finish(err("closed")));
      const watch = setInterval(() => {
        if (win.closed) return finish(err("closed"));
        let href = null;
        try { href = win.location.href; } catch (_) { return; }
        if (!href || href === "about:blank" || !href.startsWith(location.origin)) return;
        const back = navCameBack(href);
        if (navReturns.size && ![...navReturns].some((p) => back.path === p || back.path.startsWith(p.replace(/\/$/, "") + "/"))) return;
        if (state != null && back.query.state !== state) return finish(err("state differs"));
        finish(ok(back));
      }, 200);
      const limit = setTimeout(() => finish(err("timed out")), Math.max(1, typeof o.timeout === "number" ? o.timeout : 600) * 1000);
    });
  };

  // ---------- tabs: messages between the app's tabs and windows ----------
  const tabHandlers = [], tabSent = [], tabPeers = new Set();
  const tabId = Math.random().toString(36).slice(2);
  let tabChannel = null;
  const tabOpen = () => {
    if (tabChannel || typeof BroadcastChannel === "undefined" || !navPage) return tabChannel;
    tabChannel = new BroadcastChannel("ely:" + location.origin + (navBase || ""));
    tabChannel.onmessage = (e) => {
      const m = e.data || {};
      // A tab that comes or goes changes tabs.count(): draw again, or a
      // count on screen stays as it was until something else redraws.
      const before = tabPeers.size;
      if (m.$hello) { tabPeers.add(m.$hello); tabChannel.postMessage({ $here: tabId }); }
      else if (m.$here) tabPeers.add(m.$here);
      else if (m.$bye) tabPeers.delete(m.$bye);
      if (m.$hello || m.$here || m.$bye) { if (tabPeers.size !== before && uiRedraw) uiRedraw(); return; }
      if ("$value" in m) tabRun(m.$value);
    };
    tabChannel.postMessage({ $hello: tabId });
    addEventListener("pagehide", () => tabChannel.postMessage({ $bye: tabId }));
    return tabChannel;
  };
  const tabRun = (v) => {
    for (const f of tabHandlers) { try { f(v); } catch (e) { report(e); } }
    if (uiRedraw) uiRedraw();
  };
  const tabs = {
    send: (v) => {
      const plain = v === undefined ? null : JSON.parse(JSON.stringify(v));
      tabSent.push(plain);
      const c = tabOpen();
      if (c) c.postMessage({ $value: plain });
      return null;
    },
    onMessage: (f) => { tabHandlers.push(f); tabOpen(); return null; },
    count: () => (tabOpen(), tabPeers.size + 1),
    simulate: (v) => { tabRun(v); return null; },
    sent: () => tabSent.slice(),
  };

  const nav = {
    path: () => navDecode(navNoQuery(navRaw())),
    // The address's query ("?checkout_id=7") as a record of text; {} when it has none.
    query: () => {
      if (!navPage) return navQueryOf(navQueryPart(navStack[navStack.length - 1]));
      const q = navQueryOf(location.search);
      // In the hash too ("#/done?checkout_id=7"), when the screens' paths are kept there.
      if (!navPaths) Object.assign(q, navQueryOf(navQueryPart(navSplit(location.hash || "#/").path ?? "")));
      return q;
    },
    // Leave the app for another address, in this tab: a payment page or a
    // sign-in provider that sends the user back. Unlike nav.go with a web
    // address (a new tab), it works after an await, as no popup is opened.
    leave: (url, query) => {
      if (navPage) location.assign(urlSafe(urlWith(url, query)));
      return null;
    },
    // A Link's href: the address that `to` goes to.
    // A web address, encoded, with a query record's keys and values on.
    _external: (to, query) => urlSafe(urlWith(to, query)),
    // The language folder of this page of a site in several languages
    // ("es" at example.com/es/), or nil at its root.
    pageLanguage: () => pageLanguage(),
    // The same screen (its query and section too) on another language's
    // page: "" is the root's, the default language's.
    toLanguage: (folder) => {
      if (!navPage || typeof document === "undefined" || typeof document.querySelector !== "function") return null;
      if (!document.querySelector('meta[name="ely-languages"]')) return null;
      const want = String(folder || "");
      if (want === (pageLanguage() || "")) return null;
      const tail = location.search + location.hash;
      if (navPaths) {
        const root = navBase.slice(0, navBase.length - (pageLanguage() ? pageLanguage().length + 1 : 0));
        const rest = location.pathname.slice(navBase.length) || "/";
        location.assign(root + (want ? "/" + want : "") + (rest.startsWith("/") ? rest : "/" + rest) + tail);
      } else {
        const segs = (location.pathname || "/").split("/").filter(Boolean);
        if (segs.length && /\.html?$/.test(segs[segs.length - 1])) segs.pop();
        if (pageLanguage()) segs.pop();
        if (want) segs.push(want);
        location.assign("/" + segs.map((s) => s + "/").join("") + tail);
      }
      return null;
    },
    _href: (to, query) => {
      const { path, section } = navSplit(urlSafe(urlWith(to, query)));
      return navAddress(path == null ? navRaw() : navTidy(path), section);
    },
    go: (p0, query) => {
      const p = urlSafe(urlWith(p0, query));
      // A web address opens in the browser.
      if (/^[a-z][a-z0-9+.-]*:/i.test(String(p))) {
        if (navPage) window.open(String(p), "_blank", "noopener");
        return null;
      }
      const { path, section } = navSplit(p);
      const to = path == null ? navRaw() : navTidy(path);
      const here = to === navRaw();
      if (here && !section) return null;
      if (navPage) {
        const address = navAddress(to, section);
        if (here) history.replaceState({ elyDepth: navDepth() }, "", address);
        else history.pushState({ elyDepth: navDepth() + 1 }, "", address);
        // A new screen starts at its top (or at its section).
        if (!here && !section) window.scrollTo(0, 0);
      } else if (!here) navStack.push(to);
      navShown = section;
      if (section) navSeek = { name: section, smooth: true };
      else if (!here) navSeek = null;
      if (uiRedraw) uiRedraw();
      return null;
    },
    // The section in the address ("/#plans" → "plans"), or nil.
    section: () => (navPage ? navHashSection() : navShown),
    // Scroll to the view with anchor=name once it's drawn, smoothly
    // (scrollTo) or at once (jumpTo). The address stays as it is.
    scrollTo: (name) => { navSeek = { name: String(name), smooth: true }; if (uiRedraw) uiRedraw(); return null; },
    jumpTo: (name) => { navSeek = { name: String(name), smooth: false }; if (uiRedraw) uiRedraw(); return null; },
    // For the UI: the section waiting to be scrolled to, and that it was.
    _seek: () => {
      if (navOpening) {
        navOpening = false;
        const s = navHashSection();
        if (s && !navSeek) navSeek = { name: s, smooth: false };
      }
      return navSeek;
    },
    _seeked: () => { navSeek = null; return null; },
    // In place of this address (Back skips it), with its section if it has one.
    replace: (p0, query) => {
      const p = urlSafe(urlWith(p0, query));
      const { path, section } = navSplit(p);
      const to = navTidy(path ?? navRaw());
      if (to !== navRaw() && !section) navSeek = null;
      if (navPage) history.replaceState({ elyDepth: navDepth() }, "", navAddress(to, section));
      else navStack[navStack.length - 1] = to;
      navShown = section;
      if (section) navSeek = { name: section, smooth: true };
      if (uiRedraw) uiRedraw();
      return null;
    },
    back: () => {
      if (navPage) {
        if (navDepth() === 0) return false;
        history.back();
        return true;
      }
      if (navStack.length < 2) return false;
      navStack.pop();
      navShown = null;
      navSeek = null;
      if (uiRedraw) uiRedraw();
      return true;
    },
    canGoBack: () => (navPage ? navDepth() > 0 : navStack.length > 1),
    // On the path as the address holds it: each part is decoded once, by serverRoute.
    match: (pattern) => serverRoute(String(pattern), navNoQuery(navRaw())),
    // Whether the path matches; if it does, its parts are nav.params() (a Router's routes).
    at: (pattern) => {
      const m = serverRoute(String(pattern), navNoQuery(navRaw()));
      if (m) navParams = m;
      return m != null;
    },
    params: () => navParams,
    // The full address that comes back to `path` in this app, for a
    // provider's redirect_uri. The popup is waited for until it's there.
    returnAddress: (path) => {
      const p = String(path).startsWith("/") ? String(path) : "/" + path;
      navReturns.add(p);
      if (navPage) return location.origin + (navPaths ? navBase + urlSafe(p) : location.pathname + "#" + urlSafe(p));
      // On a computer (Node): an address on this computer the app will listen on.
      if (isNode) { if (!navLoopPort) navLoopPort = 49152 + Math.floor(Math.random() * 16383); return "http://127.0.0.1:" + navLoopPort + urlSafe(p); }
      return p;
    },
    // A popup that reports back: ok({path, query}) once it comes back to
    // this app's address, decoded; err("closed"), err("blocked"),
    // err("timed out") or err("state differs").
    popup: (url, query, opts) => navPopup(url, query, opts),
    // On the page a popup came back to: hand a record to the waiting popup.
    reply: (record) => {
      if (!navPage || !window.opener) return false;
      try { window.opener.postMessage({ $elyReply: record }, location.origin); } catch (_) { return false; }
      window.close();
      return true;
    },
    // Specs: the next nav.popup gives this, or err("closed") for nil.
    simulatePopup: (v) => { navSimulated = { v }; return null; },
  };

  // i2c: a sensor's bus. Real buses are the native target's (a Raspberry Pi)
  // or the Arduino target's; here DAMN_GPIO=sim writes each transfer as
  // the other targets do (damn-rt/src/i2c.rs) and reads give zeros.
  const i2cAddress = (a) => {
    if (!Number.isInteger(a) || a < 0 || a > 0x7f) panic("an I2C address is a number from 0 to 127 (0x00 to 0x7f), not " + show(a));
    return "0x" + a.toString(16).padStart(2, "0");
  };
  const i2cByte = (b) => {
    if (!Number.isInteger(b) || b < 0 || b > 255) panic("a byte is a number from 0 to 255, not " + show(b));
    return b;
  };
  const i2cCount = (n) => {
    if (!Number.isInteger(n) || n < 0 || n > 4096) panic("how many bytes to read is a number from 0 up, not " + show(n));
    return n;
  };
  const i2cReal = () => panic("real I2C needs the native target on a Raspberry Pi, or --target arduino for an Arduino or ESP32; DAMN_GPIO=sim runs the program without it");
  const i2cNote = (line) => writeErr("i2c: " + line + "\n");
  const i2c = {
    write(a, bytes) {
      const at = i2cAddress(a);
      const data = Array.isArray(bytes) ? bytes.map(i2cByte) : Number.isInteger(bytes) ? [i2cByte(bytes)] : panic("i2c.write sends a list of bytes, not " + show(bytes));
      if (!gpioSim()) i2cReal();
      i2cNote(at + " write [" + data.join(", ") + "]");
      return null;
    },
    read(a, n) {
      const at = i2cAddress(a);
      i2cCount(n);
      if (!gpioSim()) i2cReal();
      i2cNote(at + " read " + n);
      return new Array(n).fill(0);
    },
    readRegister(a, r, n) {
      const at = i2cAddress(a);
      i2cByte(r);
      i2cCount(n);
      if (!gpioSim()) i2cReal();
      i2cNote(at + " read " + n + " from register " + r);
      return new Array(n).fill(0);
    },
  };

  // bits: a 64-bit Int's bits, as natively. JavaScript's own operators work
  // on 32 bits, so numbers past those go through BigInt.
  const bits32 = (a, b) => a >= 0 && b >= 0 && a <= 0xffffffff && b <= 0xffffffff && Number.isInteger(a) && Number.isInteger(b);
  const bitsInt = (name, v) => {
    if (!Number.isInteger(v)) panic("bits." + name + " works on Ints, not " + (v === undefined ? "nothing" : show(v)));
    return BigInt(v);
  };
  const bitsPlaces = (v, high, what) => {
    if (!Number.isInteger(v) || v < 0 || v > high) panic(what + " is from 0 to " + high + ", not " + show(v));
    return BigInt(v);
  };
  const bitsOut = (b) => Number(BigInt.asIntN(64, b));
  const bits = {
    and: (a, b) => bits32(a, b) ? (a & b) >>> 0 : bitsOut(bitsInt("and", a) & bitsInt("and", b)),
    or: (a, b) => bits32(a, b) ? (a | b) >>> 0 : bitsOut(bitsInt("or", a) | bitsInt("or", b)),
    xor: (a, b) => bits32(a, b) ? (a ^ b) >>> 0 : bitsOut(bitsInt("xor", a) ^ bitsInt("xor", b)),
    not: (a) => bitsOut(~bitsInt("not", a)),
    shiftLeft: (a, n) => bits32(a, n) && n < 32 && a * 2 ** n <= Number.MAX_SAFE_INTEGER ? a * 2 ** n : bitsOut(bitsInt("shiftLeft", a) << bitsPlaces(n, 63, "a shift")),
    shiftRight: (a, n) => bits32(a, n) && n < 32 ? a >>> n : bitsOut(BigInt.asIntN(64, bitsInt("shiftRight", a)) >> bitsPlaces(n, 63, "a shift")),
    signed: (v, width) => {
      const w = bitsPlaces(width, 64, "a width in bits");
      if (w === 0n) panic("a width in bits is from 1 to 64, not 0");
      return Number(BigInt.asIntN(Number(w), bitsInt("signed", v)));
    },
  };

  // spi (damn-rt/src/spi.rs): real buses are the native target's or the
  // Arduino target's; here DAMN_GPIO=sim writes each transfer and zeros come back.
  const spiInt = (v, low, high, what) => {
    if (!Number.isInteger(v) || v < low || v > high) panic(what + " is a number from " + low + " to " + high + ", not " + (v === undefined ? "nothing" : show(v)));
    return v;
  };
  const spi = {
    transfer(chip, bytes, speed, mode) {
      spiInt(chip, 0, 63, "the chip select");
      if (!Array.isArray(bytes)) panic("spi.transfer sends a list of bytes, not " + (bytes === undefined ? "nothing" : show(bytes)));
      const data = bytes.map(i2cByte);
      if (speed != null) spiInt(speed, 1000, 80000000, "the SPI speed in Hz");
      if (mode != null) spiInt(mode, 0, 3, "the SPI mode");
      if (!gpioSim()) panic("real SPI needs the native target on a Raspberry Pi, or --target arduino for an Arduino or ESP32; DAMN_GPIO=sim runs the program without it");
      writeErr("spi: chip " + chip + " transfer [" + data.join(", ") + "]\n");
      return new Array(data.length).fill(0);
    },
  };

  // gpio: a board's pins. Real pins are the native target's (a Raspberry
  // Pi) or the Arduino target's; here DAMN_GPIO=sim runs a program
  // without a board, writing each change as the other targets do
  // (damn-rt/src/gpio.rs).
  const gpioPins = new Map();
  // gpio.simulate(pin, value) turns simulation on, and gives a pin what it reads.
  const gpioGiven = new Map();
  let gpioSimulating = false;
  const gpioSim = () => gpioSimulating || (typeof process !== "undefined" && process.env && process.env.ELYSIUM_GPIO === "sim");
  const gpioNote = (line) => writeErr("gpio: " + line + "\n");
  const gpioPin = (p) => {
    if (typeof p !== "number" || p < 0 || !Number.isInteger(p)) panic("a pin is a number from 0 up, not " + show(p));
    return p;
  };
  const gpioReal = () => panic("real pins need the native target on a Raspberry Pi, or --target arduino for an Arduino or ESP32; DAMN_GPIO=sim runs the program without them");
  const gpio = {
    output(p) { gpioPin(p); gpioPins.set(p, ["out", false]); if (!gpioSim()) gpioReal(); gpioNote("pin " + p + " output"); return null; },
    input(p, pull) {
      gpioPin(p);
      const k = pull == null || pull === "" ? "none" : String(pull);
      if (!["up", "down", "none"].includes(k)) panic('a pull is "up", "down" or "none", not "' + k + '"');
      const given = gpioGiven.get(p);
      gpioPins.set(p, ["in", typeof given === "boolean" ? given : k === "up"]);
      if (!gpioSim()) gpioReal();
      gpioNote("pin " + p + " input" + (k === "up" ? " (pull up)" : k === "down" ? " (pull down)" : ""));
      return null;
    },
    write(p, on) {
      gpioPin(p);
      const m = gpioPins.get(p);
      if (!m || m[0] !== "out") panic("pin " + p + " isn't an output: call gpio.output(" + p + ") first");
      m[1] = !!on;
      if (!gpioSim()) gpioReal();
      gpioNote("pin " + p + " " + (on ? "on" : "off"));
      return null;
    },
    read(p) {
      gpioPin(p);
      const m = gpioPins.get(p);
      if (!m) panic("pin " + p + " isn't set up: call gpio.input(" + p + ") first");
      if (!gpioSim()) gpioReal();
      return m[1];
    },
    analogRead(p) {
      gpioPin(p);
      if (!gpioSim()) gpioReal();
      const given = gpioGiven.get(p);
      return typeof given === "number" ? given : 0;
    },
    simulate(p, value) {
      gpioPin(p);
      gpioSimulating = true;
      if (typeof value === "boolean") {
        gpioGiven.set(p, value);
        const m = gpioPins.get(p);
        if (m && m[0] === "in") m[1] = value;
      } else if (typeof value === "number") {
        gpioGiven.set(p, Math.trunc(value));
      } else panic("gpio.simulate takes a Bool (what a digital pin reads) or a number (an analog reading), not " + show(value));
      return null;
    },
    pwm(p, duty) {
      gpioPin(p);
      if (!gpioSim()) gpioReal();
      gpioNote("pin " + p + " pwm " + Math.round(Math.min(1, Math.max(0, Number(duty) || 0)) * 100) + "%");
      return null;
    },
  };

  // server: answer HTTP requests with node:http. The rules match the native
  // runtime (damn-rt/src/server.rs): the handler gets {method, path,
  // query, headers, body} and gives text, a reply record, nil (404) or a
  // value sent as JSON; an error it throws is a 500 and the server goes on.
  const serverTypes = { html: "text/html; charset=utf-8", htm: "text/html; charset=utf-8", css: "text/css; charset=utf-8", js: "text/javascript; charset=utf-8", mjs: "text/javascript; charset=utf-8", json: "application/json", txt: "text/plain; charset=utf-8", md: "text/plain; charset=utf-8", svg: "image/svg+xml", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", ico: "image/x-icon", wasm: "application/wasm", mp4: "video/mp4", wav: "audio/wav", mp3: "audio/mpeg", woff2: "font/woff2" };
  const serverDecode = (t) => { try { return decodeURIComponent(String(t).replace(/\+/g, " ")); } catch (_) { return String(t).replace(/\+/g, " "); } };
  const serverReply = (status, body, type) => ({ status, headers: { "content-type": type }, body });
  // A whole reply cut to the Range a GET asks for: a 206 with that part, a
  // 416 past the end, or the reply as it was (several ranges, or an
  // If-Range that isn't the reply's ETag or Last-Modified).
  function serverRanged(range, ifRange, [status, h, body]) {
    if (status !== 200 || !range || h["content-range"] || h["content-encoding"]) return [status, h, body];
    if (ifRange && h.etag !== ifRange && h["last-modified"] !== ifRange) return [status, h, body];
    const m = range.length > 200 ? null : /^bytes=(\d*)-(\d*)$/.exec(range.replace(/\s+/g, ""));
    if (!m || (m[1] === "" && m[2] === "")) return [status, h, body];
    const buf = typeof body === "string" ? Buffer.from(body) : body, len = buf.length;
    let a, b;
    if (m[1] === "") { const n = Number(m[2]); if (n === 0) a = len; else { a = Math.max(0, len - n); b = len - 1; } }
    else { a = Number(m[1]); b = m[2] === "" ? len - 1 : Math.min(len - 1, Number(m[2])); }
    if (a >= len) { const out = { ...h, "content-range": "bytes */" + len }; delete out["content-type"]; return [416, out, ""]; }
    if (b < a) return [status, h, body];
    return [206, { ...h, "content-range": "bytes " + a + "-" + b + "/" + len }, buf.subarray(a, b + 1)];
  }
  // server.file's headers: its type, and what a client carrying on a
  // download checks it by (an ETag of its size and time, Last-Modified).
  function fileHeaders(path, len) {
    const h = { "content-type": serverTypes[String(path).split(".").pop().toLowerCase()] || "application/octet-stream" };
    try {
      const secs = Math.floor(nodeFs.statSync(String(path)).mtimeMs / 1000);
      h.etag = '"' + len.toString(16) + "-" + secs.toString(16) + '"';
      h["last-modified"] = new Date(secs * 1000).toUTCString();
    } catch {}
    h["accept-ranges"] = "bytes";
    return h;
  }
  // The reply to a request whose handler failed: what the server's onError
  // gives for it, or a plain 500. What went wrong is printed and told to the
  // program, never sent: it's not the client's to read.
  async function serverFailed(e, record, onError) {
    const note = (x) => { writeErr("error in the handler: " + errorRecord(x).message + "\n"); flush(); };
    note(e);
    if (onError == null) tellError(e);
    else {
      try {
        const got = await onError(record, errorRecord(e));
        if (got != null) {
          const [status, h, body] = serverToReply(got);
          // (Given as text or data, with no status of its own.)
          return [status === 200 ? 500 : status, h, body];
        }
      } catch (x) { note(x); }
    }
    return [500, { "content-type": "text/plain; charset=utf-8" }, "Internal Server Error"];
  }
  function serverToReply(v) {
    const plain = "text/plain; charset=utf-8";
    if (v == null) return [404, { "content-type": plain }, "Not found"];
    // (durable.connect's reply, to a request that isn't a WebSocket's.)
    if (typeof v.__connect === "function") return [426, { "content-type": plain }, "This address is a WebSocket"];
    if (typeof v === "string") return [200, { "content-type": plain }, v];
    // A reply record (from server.text, html, json, response or file) has
    // exactly a whole-number status, headers and a body; any other record,
    // such as {"status": "ok"}, is data, sent as JSON.
    if (typeof v === "object" && !Array.isArray(v) && Number.isInteger(v.status) && v.headers != null && typeof v.headers === "object" && !Array.isArray(v.headers) && Object.keys(v).length === 3 && "body" in v) {
      const headers = {};
      for (const [k, x] of Object.entries(v.headers || {})) headers[k.toLowerCase()] = String(x);
      let body = v.body;
      if (body == null) body = "";
      else if (Array.isArray(body)) body = Buffer.from(body);
      else if (typeof body !== "string") { if (!headers["content-type"]) headers["content-type"] = "application/json"; body = jsonText(body); }
      return [Number(v.status), headers, body];
    }
    return [200, { "content-type": "application/json" }, jsonText(v)];
  }
  // server.listen(port, {"GET /users/:id": f, "/health": g}): the first
  // route whose path matches the request's (as sent, each part decoded once)
  // and whose method is the request's (none: any) answers, given the request
  // with its parts as `params`. A path only other methods take is a 405
  // (with Allow); no path at all, a 404.
  function serverTable(table) {
    const routes = Object.entries(table).map(([key, f]) => {
      const m = String(key).trim().match(/^([A-Za-z]+)\s+(\S.*)$/);
      return { method: m ? m[1].toUpperCase() : null, pattern: m ? m[2] : String(key).trim(), f };
    });
    return (record, raw) => {
      const allowed = [];
      for (const r of routes) {
        const params = serverRoute(r.pattern, raw);
        if (!params) continue;
        if (r.method && r.method !== record.method && !(r.method === "GET" && record.method === "HEAD")) { if (!allowed.includes(r.method)) allowed.push(r.method); continue; }
        record.params = params;
        return r.f(record);
      }
      if (allowed.length) return { status: 405, headers: { allow: allowed.join(", ") }, body: "Method not allowed" };
      return null;
    };
  }
  function serverRoute(pattern, path) {
    const ps = String(pattern).replace(/^\/+|\/+$/g, "").split("/");
    const xs = String(path).split("?")[0].replace(/^\/+|\/+$/g, "").split("/");
    const out = {};
    for (let i = 0; i < ps.length; i++) {
      if (ps[i] === "*" && i === ps.length - 1) { out["*"] = xs.slice(i).join("/"); return out; }
      if (i >= xs.length) return null;
      if (ps[i].startsWith(":")) { if (xs[i] === "") return null; out[ps[i].slice(1)] = serverDecode(xs[i]); }
      else if (ps[i] !== xs[i]) return null;
    }
    return ps.length === xs.length ? out : null;
  }
  // WebSockets: sockets kept open, by id (RFC 6455 frames on the raw socket).
  const serverSockets = new Map();
  let serverNextId = 1;
  function wsFrame(opcode, payload) {
    const n = payload.length;
    const head = n < 126 ? Buffer.from([0x80 | opcode, n]) : n < 65536 ? Buffer.from([0x80 | opcode, 126, n >> 8, n & 255]) : (() => { const b = Buffer.alloc(10); b[0] = 0x80 | opcode; b[1] = 127; b.writeBigUInt64BE(BigInt(n), 2); return b; })();
    return Buffer.concat([head, payload]);
  }
  function wsSend(id, text) {
    const sk = serverSockets.get(Number(id));
    if (!sk || sk.closed) return false;
    sk.socket.write(wsFrame(1, Buffer.from(String(text), "utf8")));
    return true;
  }
  function wsEvent(live, kind, sk, text) {
    if (live == null) return;
    try {
      const reply = live({ kind, id: sk.id, path: sk.path, text });
      if (kind === "message" && typeof reply === "string") wsSend(sk.id, reply);
    } catch (e) {
      writeErr("error in the socket handler: " + (e instanceof Thrown ? messageOf(e.value) : e.message) + "\n");
    }
  }
  function wsOpen(live, req, socket) {
    const key = String(req.headers["sec-websocket-key"] || "").trim();
    const accept = nodeRequire("crypto").createHash("sha1").update(key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
    socket.write("HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: " + accept + "\r\n\r\n");
    socket.setNoDelay(true);
    const sk = { id: serverNextId++, path: serverDecode(String(req.url).split("?")[0]), socket, pending: Buffer.alloc(0), parts: [], closed: false };
    serverSockets.set(sk.id, sk);
    const close = () => {
      if (!serverSockets.has(sk.id)) return;
      sk.closed = true;
      serverSockets.delete(sk.id);
      wsEvent(live, "close", sk, "");
    };
    socket.on("data", (chunk) => {
      sk.pending = Buffer.concat([sk.pending, chunk]);
      for (;;) {
        const b = sk.pending;
        if (b.length < 2) break;
        const fin = (b[0] & 0x80) !== 0, op = b[0] & 15, masked = (b[1] & 0x80) !== 0;
        let n = b[1] & 127, at = 2;
        if (n === 126) { if (b.length < 4) break; n = b.readUInt16BE(2); at = 4; }
        else if (n === 127) { if (b.length < 10) break; n = Number(b.readBigUInt64BE(2)); at = 10; }
        const mask = masked ? b.subarray(at, at + 4) : null;
        if (masked) at += 4;
        if (b.length < at + n) break;
        const payload = Buffer.from(b.subarray(at, at + n));
        if (mask) for (let i = 0; i < payload.length; i++) payload[i] ^= mask[i % 4];
        sk.pending = b.subarray(at + n);
        if (op <= 2) {
          sk.parts.push(payload);
          if (fin) { const text = Buffer.concat(sk.parts).toString("utf8"); sk.parts = []; wsEvent(live, "message", sk, text); }
        } else if (op === 8) { socket.end(wsFrame(8, Buffer.alloc(0))); close(); return; }
        else if (op === 9) socket.write(wsFrame(10, payload));
      }
    });
    // The HTTP server keeps sockets half open: a client that just goes away
    // only ends its side.
    socket.on("end", () => { socket.end(); close(); });
    socket.on("close", close);
    socket.on("error", close);
    wsEvent(live, "open", sk, "");
  }
  // ---------- Durable objects (a `durable class` in a Worker) ----------
  // How to make each class's object, and its binding in the Worker's env.
  const durableMakers = {}, durableBindings = {};
  const durableMake = (kind, make) => { durableMakers[kind] = make; };
  // The Durable Object whose Damn object is being made.
  let durableMaking = null;
  const durablePlain = (v) => {
    const bad = notPlain(v);
    if (bad) panic("a durable object takes, gives and keeps plain data (numbers, strings, lists, records), not a " + bad);
    return v === undefined ? null : v;
  };
  // A call on `durable.get("Room", name)`: asked of the object, wherever it runs.
  async function durableCall(object, method, args) {
    const r = await object.$stub.damnCall(method, args.map(durablePlain));
    if ("value" in r) return r.value;
    if ("thrown" in r) throw new Thrown(r.exception ? createException(r.thrown) : r.thrown);
    return panic(r.panic);
  }
  function durableStub(kind, name) {
    const space = workerEnv && workerEnv[durableBindings[kind]];
    if (!space || typeof space.idFromName !== "function") panic("the Worker has no durable object binding " + durableBindings[kind] + " (the build writes it in wrangler.toml)");
    const stub = space.get(space.idFromName(String(name)));
    return new Proxy({}, { get: (_, k) => (k === "$stub" ? stub : typeof k === "string" && k !== "then" ? (...a) => durableCall({ $stub: stub }, k, a) : undefined) });
  }
  // durable.connect's reply: the object answers the request itself.
  class Joined { constructor(stub) { this.stub = stub; } }
  // A socket of a Durable Object as the program sees it. What it knows is
  // kept with the socket (an attachment), so it's there after the object slept.
  const durableOpen = (ws) => ws.readyState === undefined || ws.readyState === 1;
  function durableSocket(ws) {
    const own = () => { let a = null; try { a = ws.deserializeAttachment(); } catch {} return a && a.damn ? a : { damn: true, id: 0, path: "", query: {}, kept: a ?? null }; };
    const { id, path, query } = own();
    return {
      id, path, query,
      send: (text) => { if (!durableOpen(ws)) return false; try { ws.send(String(text)); return true; } catch { return false; } },
      close: () => { try { ws.close(1000); } catch {} return null; },
      keep: (v) => { ws.serializeAttachment({ ...own(), kept: durablePlain(v) }); return null; },
      kept: () => own().kept,
    };
  }
  // `this.storage`, `this.sql`, `this.alarm(ms)` and `this.sockets()` there.
  function durableState(database) {
    const ctx = durableMaking, kv = ctx.storage.kv, sql = ctx.storage.sql;
    let db = null;
    return {
      storage: {
        get: (k) => kv.get(k) ?? null,
        set: (k, v) => { kv.put(k, durablePlain(v)); return null; },
        delete: (k) => kv.delete(k),
        list: (prefix) => [...kv.list({ prefix })].map(([key, value]) => ({ key, value: value ?? null })),
      },
      sql: () => {
        if (db) return db;
        const id = sqliteNext++;
        sqliteDbs.set(id, {
          exec: (text) => { sql.exec(text).toArray(); },
          prepare: (text) => ({
            all: (...p) => sql.exec(text, ...p).toArray(),
            run: (...p) => {
              sql.exec(text, ...p).toArray();
              const r = sql.exec("SELECT changes() AS n, last_insert_rowid() AS id").one();
              return { changes: r.n, lastInsertRowid: r.id };
            },
          }),
          atomic: (work) => {
            const undo = {};
            try { return ctx.storage.transactionSync(() => { if (work() !== true) throw undo; return true; }); } catch (e) { if (e === undo) return false; throw e; }
          },
          close: () => {},
        });
        return (db = database(id));
      },
      alarm: (ms) => {
        const done = running();
        const set = ms == null ? ctx.storage.deleteAlarm() : ctx.storage.setAlarm(Date.now() + Math.max(0, Number(ms)));
        set.catch(report).then(done);
        return null;
      },
      sockets: () => ctx.getWebSockets().filter(durableOpen).map(durableSocket),
    };
  }
  // The class Cloudflare runs for a `durable class`.
  function durableClass(Base, kind, binding) {
    durableBindings[kind] = binding;
    return class extends Base {
      constructor(ctx, env) {
        super(ctx, env);
        // The program's main first (it sets its variables), then the object.
        ctx.blockConcurrencyWhile(async () => {
          await workerStart(env);
          durableMaking = ctx;
          try { this.object = durableMakers[kind](); } finally { durableMaking = null; }
        });
      }
      damnCall(method, args) {
        return workerIn(this.ctx, async () => {
          try {
            return { value: durablePlain(await this.object[method](...args)) };
          } catch (e) {
            if (!(e instanceof Thrown)) { report(e); return { panic: errorText(e) }; }
            return notPlain(e.value) ? { thrown: messageOf(e.value), exception: true } : { thrown: e.value };
          }
        });
      }
      fetch(request) {
        return workerIn(this.ctx, async () => {
          if (String(request.headers.get("upgrade") || "").toLowerCase() !== "websocket") return new Response("This address is a WebSocket", { status: 426 });
          const [client, ws] = Object.values(new WebSocketPair());
          const url = new URL(request.url), query = {};
          for (const [k, v] of url.searchParams) Object.defineProperty(query, k, { value: v, enumerable: true, writable: true, configurable: true });
          const last = Math.max(0, ...this.ctx.getWebSockets().map((s) => durableSocket(s).id));
          this.ctx.acceptWebSocket(ws);
          ws.serializeAttachment({ damn: true, id: last + 1, path: serverDecode(url.pathname), query, kept: null });
          await this.heard(ws, "open", "");
          // A browser that asked for subprotocols wants one of them back.
          const asked = (request.headers.get("sec-websocket-protocol") || "").split(",")[0].trim();
          return new Response(null, { status: 101, webSocket: client, headers: asked ? { "sec-websocket-protocol": asked } : {} });
        });
      }
      async heard(ws, event, text) {
        try { await this.object.socket(durableSocket(ws), event, text); } catch (e) { writeErr("error in the socket handler: " + errorText(e) + "\n"); tellError(e); }
      }
      webSocketMessage(ws, message) {
        return workerIn(this.ctx, () => this.heard(ws, "message", typeof message === "string" ? message : new TextDecoder().decode(message)));
      }
      webSocketClose(ws, code) {
        return workerIn(this.ctx, async () => {
          await this.heard(ws, "close", "");
          try { ws.close(code >= 1000 && code < 5000 && ![1004, 1005, 1006, 1015].includes(code) ? code : 1000); } catch {}
        });
      }
      webSocketError(ws) { return workerIn(this.ctx, () => this.heard(ws, "close", "")); }
      alarm() { return workerIn(this.ctx, () => this.object.alarm()); }
    };
  }
  // A Worker's fetch(request, env): the program's main runs on the first
  // request; each request becomes the same record as on Node, and the
  // handler's reply a Response.
  // server.pass(headers): the site behind the Worker answers, its reply sent
  // on as it comes (a large file, a part of one, a WebSocket), with these
  // headers added.
  class Passed { constructor(headers) { this.headers = headers; } }
  // (What Cloudflare does to pages by itself is off for them: it would take
  // `auth@0.2.0` for an email address, and hide it.)
  const workerAsIs = { cf: { scrapeShield: false, apps: false } };
  const workerSite = (request) => (workerEnv && workerEnv.ASSETS ? workerEnv.ASSETS.fetch(request) : fetch(request, workerAsIs));
  async function workerPass(request, whole, headers) {
    // What the visitor can unpack: Cloudflare writes its own list over the
    // request's and keeps theirs in cf. The site is asked for that and no
    // more, or `curl .../install.sh | sh` would be given gzip.
    const asked = request.cf && request.cf.clientAcceptEncoding !== undefined ? request.cf.clientAcceptEncoding : request.headers.get("accept-encoding");
    const takes = String(asked || "").toLowerCase();
    const on = new Headers(request.headers);
    on.set("accept-encoding", takes || "identity");
    const r = await workerSite(new Request(request, whole.length ? { headers: on, body: whole } : { headers: on }));
    const more = Object.entries(headers || {});
    const packed = (r.headers.get("content-encoding") || "").toLowerCase();
    const unpack = packed && packed !== "identity" && r.status === 200 && !takes.includes(packed) && !takes.includes("*");
    // A page Cloudflare unpacked on the way here, and won't pack again once
    // it's told no-transform: a Response with this header is packed as it goes.
    const plain = !packed && r.status === 200 && r.body && takes.includes("gzip") && more.some(([k, v]) => /^cache-control$/i.test(k) && /no-transform/i.test(v))
      && /^(text\/|application\/(json|javascript|xml|manifest\+json|x-sh)|image\/svg)/i.test(r.headers.get("content-type") || "");
    if (r.webSocket || (!more.length && !unpack)) return r;
    const h = new Headers(r.headers);
    // (fetch has unpacked the body already: without this header it goes out plain.)
    if (unpack) { h.delete("content-encoding"); h.delete("content-length"); }
    if (plain) { h.set("content-encoding", "gzip"); h.delete("content-length"); }
    for (const [k, v] of more) {
      const had = h.get(k);
      // (`vary` and `cache-control` are lists: the site's own part stays.)
      if (!/^(vary|cache-control)$/i.test(k) || !had) h.set(k, String(v));
      else if (!had.split(",").some((x) => x.trim().toLowerCase() === String(v).toLowerCase())) h.set(k, had + ", " + v);
    }
    return new Response(r.body, { status: r.status, statusText: r.statusText, headers: h });
  }
  // The program's main, once, before the first request or trigger.
  function workerStart(env) {
    workerEnv = env || {};
    if (!workerStarted) {
      workerStarted = (async () => {
        if (!workerMain) return;
        try { await workerMain(); } catch (e) { report(e); }
        flush();
      })();
    }
    return workerStarted;
  }
  // A cron trigger: runs the functions whose schedules it stands for
  // (`crons` has them by cron line, as the build wrote them in wrangler.toml).
  const workerScheduled = (event, env, ctx, crons) => workerIn(ctx, async () => {
    await workerStart(env);
    const specs = crons[event.cron] || [];
    let failed = null;
    for (const [spec, fn] of workerJobs) {
      if (!specs.includes(spec)) continue;
      try { await fn(); } catch (e) { report(e); failed = failed || e; }
    }
    if (failed) throw failed;
  });
  const workerFetch = (request, env, ctx) => workerIn(ctx, () => workerAnswer(request, env));
  async function workerAnswer(request, env) {
    await workerStart(env);
    const plain = { "content-type": "text/plain; charset=utf-8" };
    if (!workerServer) return new Response("The program didn't call server.listen", { status: 500, headers: plain });
    const url = new URL(request.url);
    const own = (o, k, v) => Object.defineProperty(o, k, { value: v, enumerable: true, writable: true, configurable: true });
    const query = {};
    for (const p of url.search.replace(/^\?/, "").split("&")) if (p) { const i = p.indexOf("="); own(query, serverDecode(i < 0 ? p : p.slice(0, i)), i < 0 ? "" : serverDecode(p.slice(i + 1))); }
    const headers = {};
    for (const [k, x] of request.headers) own(headers, k.toLowerCase(), x);
    const whole = new Uint8Array(await request.arrayBuffer());
    const record = { method: request.method, path: serverDecode(url.pathname), query, headers, body: new TextDecoder().decode(whole), bytes: Array.from(whole) };
    let out;
    try {
      let got = workerServer.table ? workerServer.table(record, url.pathname) : workerServer.handler(record);
      if (got != null && typeof got.then === "function") got = await got;
      if (got instanceof Joined) { flush(); return await got.stub.fetch(request); }
      if (got instanceof Passed) { flush(); return await workerPass(request, whole, got.headers); }
      out = serverToReply(got);
      if (request.method === "GET" && typeof Buffer !== "undefined") out = serverRanged(String(headers.range || ""), String(headers["if-range"] || ""), out);
    } catch (e) {
      out = await serverFailed(e, record, workerServer.onError);
    }
    flush();
    const [status, h, body] = out;
    return new Response(request.method === "HEAD" || status === 204 || status === 304 ? null : body, { status, headers: h });
  }
  const server = {
    listen(port, handler, live) {
      // In a Worker, Cloudflare listens: each request comes to workerFetch.
      if (globalThis.__elyWorker) {
        workerServer = { handler, onError: port != null && typeof port === "object" ? port.onError : null, table: handler != null && typeof handler === "object" ? serverTable(handler) : null };
        return null;
      }
      needNode("server.listen");
      // In place of the port, {port, cert, key} serves HTTPS. Only this
      // computer reaches it, unless "host" (or the HOST variable) opens it
      // up: "0.0.0.0" for every network.
      let tls = null;
      let host = process.env.HOST || "127.0.0.1";
      // The most a request's body may be ("maxBody"): 64 MB unless given.
      let maxBody = 64 * 1024 * 1024;
      // What answers a request whose handler failed ("onError").
      let onError = null;
      if (port != null && typeof port === "object") {
        const o = port;
        if (o.host != null) host = String(o.host);
        onError = o.onError ?? null;
        if (o.maxBody != null && Number(o.maxBody) >= 0) maxBody = Number(o.maxBody);
        port = o.port ?? (o.cert != null ? 443 : 8080);
        if (o.cert != null || o.key != null) {
          if (o.cert == null || o.key == null) panic("HTTPS needs both a cert and a key");
          const fs = nodeRequire("fs");
          try { tls = { cert: fs.readFileSync(String(o.cert)), key: fs.readFileSync(String(o.key)) }; }
          catch (e) { panic("can't read the certificate or key: " + e.message); }
        }
      }
      // A record of routes in place of a handler (server.route's table).
      const table = handler != null && typeof handler === "object" ? serverTable(handler) : null;
      // A request as the handler gets it, and its path as it was sent.
      const recordOf = (req, whole) => {
        const [path, q = ""] = String(req.url).split(/\?(.*)/s);
        const asked = new Map(), fields = new Map();
        for (const p of q.split("&")) if (p) { const i = p.indexOf("="); asked.set(serverDecode(i < 0 ? p : p.slice(0, i)), i < 0 ? "" : serverDecode(p.slice(i + 1))); }
        // (HTTP/2's own fields, `:path` and the rest, aren't headers: its
        // `:authority` is the host.)
        for (const [k, x] of Object.entries(req.headers)) if (k[0] !== ":") fields.set(k, Array.isArray(x) ? x.join(", ") : String(x));
        if (!fields.has("host") && req.headers[":authority"] != null) fields.set("host", String(req.headers[":authority"]));
        // Names from the request are plain keys, `__proto__` too.
        const query = Object.fromEntries(asked), headers = Object.fromEntries(fields);
        // The body as text, and its exact bytes (an upload, a picture).
        return [{ method: req.method, path: serverDecode(path), query, headers, body: whole.toString("utf8"), bytes: Array.from(whole) }, path];
      };
      const onRequest = (req, res) => {
        const chunks = [];
        let size = 0, refused = false;
        const tooLarge = () => {
          refused = true;
          const text = "The request is larger than this server takes (" + maxBody + " bytes)";
          res.writeHead(413, Object.assign({ "content-type": "text/plain; charset=utf-8", "content-length": Buffer.byteLength(text) }, req.httpVersionMajor >= 2 ? {} : { connection: "close" }));
          res.end(text);
          req.resume();
        };
        if (Number(req.headers["content-length"] || 0) > maxBody) { tooLarge(); return; }
        req.on("data", (c) => { if (refused) return; size += c.length; if (size > maxBody) { chunks.length = 0; tooLarge(); return; } chunks.push(c); });
        req.on("end", () => {
          if (refused) return;
          const [record, path] = recordOf(req, Buffer.concat(chunks));
          const send = (got) => {
            let out;
            try { out = serverToReply(got); } catch (e) { failed(e); return; }
            if (req.method === "GET") out = serverRanged(String(req.headers.range || ""), String(req.headers["if-range"] || ""), out);
            const [status, h, body] = out;
            res.writeHead(status, Object.assign(h, { "content-length": Buffer.byteLength(body) }, req.httpVersionMajor >= 2 ? {} : { connection: "close" }));
            res.end(req.method === "HEAD" ? undefined : body);
          };
          const failed = async (e) => {
            const [status, h, body] = await serverFailed(e, record, onError);
            res.writeHead(status, Object.assign(h, { "content-length": Buffer.byteLength(body) }, req.httpVersionMajor >= 2 ? {} : { connection: "close" }));
            res.end(req.method === "HEAD" ? undefined : body);
          };
          let got;
          try { got = table ? table(record, path) : handler(record); } catch (e) { failed(e); return; }
          // An `async func` handler gives a promise: other requests are
          // answered while it waits.
          if (got != null && typeof got.then === "function") got.then(send, failed);
          else send(got);
        });
      };
      // HTTPS speaks HTTP/2 to a client that offers it (every browser), and
      // HTTP/1.1 to the rest.
      const srv = tls ? nodeRequire("http2").createSecureServer(Object.assign({ allowHTTP1: true }, tls), onRequest) : nodeRequire("http").createServer(onRequest);
      srv.on("upgrade", (req, socket) => {
        const refuse = () => socket.end("HTTP/1.1 400 Bad Request\r\nconnection: close\r\n\r\n");
        if (String(req.headers.upgrade || "").toLowerCase() !== "websocket") { refuse(); return; }
        if (live != null) { wsOpen(live, req, socket); return; }
        // With no `live`, the handler may hand it to a durable object (durable.connect).
        (async () => {
          const [record, path] = recordOf(req, Buffer.alloc(0));
          const got = await (table ? table(record, path) : handler(record));
          if (got && typeof got.__connect === "function") wsOpen(got.__connect, req, socket);
          else refuse();
        })().catch((e) => { writeErr("error in the handler: " + errorText(e) + "\n"); refuse(); });
      });
      srv.on("error", (e) => { writeErr("can't listen on port " + port + ": " + e.message + "\n");
        // A server that couldn't start ends the program, timers or not.
        if (srv.listening) process.exitCode = 1;
        else process.exit(1);
      });
      srv.listen(Number(port), host, () => write("Listening on " + (tls ? "https" : "http") + "://localhost:" + srv.address().port + "\n"));
      return null;
    },
    text: (body, status) => serverReply(status ?? 200, typeof body === "string" ? body : show(body), "text/plain; charset=utf-8"),
    html: (body, status) => serverReply(status ?? 200, String(body), "text/html; charset=utf-8"),
    json: (v, status) => serverReply(status ?? 200, jsonText(v), "application/json"),
    pass: (headers) => (globalThis.__elyWorker ? new Passed(headers) : null),
    response: (status, body, headers) => { const h = {}; for (const [k, x] of Object.entries(headers || {})) h[k] = String(x); return { status, headers: h, body: body ?? null }; },
    file(path) {
      needNode("server.file");
      if (String(path).split("/").includes("..")) return null;
      try { const bytes = nodeFs.readFileSync(String(path)); return { status: 200, headers: fileHeaders(path, bytes.length), body: Array.from(bytes) }; }
      catch (_) { return null; }
    },
    // server.page's files, built into the program: the one a GET asks for,
    // index.html for "/" and for a path with no file of its own (a screen's
    // path), or nil (for the program's own routes).
    _page(files, req) {
      if (req == null || (req.method !== "GET" && req.method !== "HEAD")) return null;
      const path = String(req.path || "/").replace(/^\/+/, "");
      const own = (k) => Object.prototype.hasOwnProperty.call(files, k);
      const key = path === "" ? "index.html" : own(path) ? path : path.split("/").pop().includes(".") ? null : "index.html";
      if (key == null || !own(key)) return null;
      return { status: 200, headers: { "content-type": serverTypes[key.split(".").pop().toLowerCase()] || "application/octet-stream" }, body: Array.from(Buffer.from(String(files[key]), "base64")) };
    },
    // (std/durable, in a Worker: see Durable objects above.)
    _durable: durableStub,
    _durableState: durableState,
    _durableJoin: (object, req) => new Joined(object.$stub),
    _atomic: (id, work) => sqliteWith(id, (d) => d.atomic(work)) ?? false,
    // Cloudflare's rate limiter, in a Worker that has it.
    async _ratelimit(name, key, rule) {
      const limiter = workerEnv && workerEnv[name];
      if (limiter && typeof limiter.limit === "function") return (await limiter.limit({ key })).success;
      if (rule == null) panic("the Worker has no rate limiter " + name + ": give it to \"ratelimits\" in damn.json's \"worker\"");
      return true;
    },
    route: serverRoute,
    send: (id, text) => wsSend(id, typeof text === "string" ? text : show(text)),
    broadcast: (text) => { let n = 0; for (const id of [...serverSockets.keys()]) if (wsSend(id, typeof text === "string" ? text : show(text))) n++; return n; },
    close: (id) => {
      const sk = serverSockets.get(Number(id));
      if (!sk) return false;
      sk.socket.end(wsFrame(8, Buffer.alloc(0)));
      return true;
    },
  };

  // worker: the portable worker API. Each worker echoes what it's sent.
  const workers = new Map();
  let workerCount = 0;
  const workerOf = (id) => { const w = workers.get(id); if (!w) panic("no running worker " + show(id, undefined, true)); return w; };
  const worker = {
    create: (label) => { const id = "worker_" + (++workerCount); workers.set(id, { label, queue: [] }); return id; },
    isRunning: (id) => workers.has(id),
    post: (id, msg) => { workerOf(id).queue.push(msg); return true; },
    receive: (id) => { const w = workerOf(id); return w.queue.length ? w.queue.shift() : ""; },
    send: (id, msg) => { workerOf(id); return msg; },
    wait: (id) => { const w = workerOf(id); return w.queue.length ? w.queue.shift() : ""; },
    activeCount: () => workers.size,
    terminate: (id) => { workers.delete(id); return null; },
    terminateAll: () => { workers.clear(); return null; },
  };
  const notYet = (mod) => new Proxy({}, { get: (_, k) => () => panic(mod + "." + String(k) + " isn't available on the JavaScript target yet") });
  // ---------- game (decision 26) ----------
  // An immediate-mode 2D game: `run` calls the frame function about 60 times
  // a second with the seconds since the last frame, and it draws each time.
  // In a page it draws on a <canvas>; without one (Node, specs) the input
  // reads as idle and drawing does nothing, so game logic can be tested.
  const game = (() => {
    let ctx = null, W = 0, H = 0, start = 0, audio = null;
    // A game that fills the page (`game.run(title, 0, 0, frame)`), its
    // smallest size (`game.minSize`), and CSS pixels per game pixel.
    let fill = false, minW = 0, minH = 0, scale = 1;
    // A filling game's size for a page w × h: a game pixel a CSS pixel, or
    // smaller to be at least the smallest size (as damn-rt's fill_size).
    const fillSize = (w, h) => {
      let k = 1;
      if (minW > 0 && w > 0) k = Math.min(k, w / minW);
      if (minH > 0 && h > 0) k = Math.min(k, h / minH);
      k = Math.max(k, 0.05);
      return [Math.round(w / k), Math.round(h / k), k];
    };
    // Pictures from the game's assets folder, by name. One that is still
    // loading isn't drawn yet.
    const images = new Map();
    // The picture `assets/<name>`, once it has loaded (it starts loading the first time).
    const picture = (name) => {
      let img = images.get(name);
      if (!img) {
        img = new Image();
        img.onerror = () => writeErr(`can't load the image assets/${name}\n`);
        img.src = assetUrl("assets/" + name);
        images.set(name, img);
      }
      return img.complete && img.naturalWidth ? img : null;
    };
    // Sounds by name: a promise of the decoded audio.
    const sounds = new Map();
    // Videos by name: a <video> element, never added to the page.
    const videos = new Map();
    let down = new Set(), pressed = new Set();
    let mx = 0, my = 0, mdown = false, mpressed = false, wheel = 0;
    let mbuttons = new Set(), mbpressed = new Set();
    // Files from the computer dropped on the game this frame, and how many
    // are held over it.
    let drops = [], filesOver = 0;
    let frames = 0;
    // Game controllers and joysticks, read once a frame (the web's Gamepad
    // API; "standard" ones have their buttons in the standard order), and
    // their buttons a frame before, for padPressed.
    let pads = [], padsBefore = [];
    // MIDI inputs (the Web MIDI API), asked for the first time a program
    // binds a midi: control; each keeps the bytes that came since input
    // last read them.
    let midiAsked = false, midiIns = [];
    const midiStart = () => {
      if (midiAsked) return null;
      midiAsked = true;
      if (typeof navigator === "undefined" || !navigator.requestMIDIAccess) return null;
      navigator.requestMIDIAccess().then((access) => {
        const list = () => {
          const kept = new Map(midiIns.map((m) => [m.port.id, m]));
          midiIns = [...access.inputs.values()].filter((p) => p.state !== "disconnected").map((port) => {
            const m = kept.get(port.id) ?? { port, bytes: [] };
            port.onmidimessage = (e) => { for (const b of e.data) m.bytes.push(b); };
            return m;
          });
        };
        list();
        access.onstatechange = list;
      }, () => {});
      return null;
    };
    const readPads = () => {
      padsBefore = pads.map((p) => p.buttons.map((b) => b.value));
      const all = typeof navigator !== "undefined" && navigator.getGamepads ? [...navigator.getGamepads()] : [];
      pads = all.filter((p) => p && p.connected);
    };
    // What was typed this frame, for a TextField ("\b" for a Backspace, "\n" for Enter).
    let typed = "";
    // The game menu's TextFields drawn last frame (where a tap starts typing),
    // whether one has the typing, and the hidden text box that takes it.
    let fields = [], typing = false, typist = null;
    // Pasted text in a TextField: one line (line breaks and tabs become spaces).
    const oneLine = (t) => String(t ?? "").replace(/\r\n|[\r\n\t]/g, " ").replace(/[\u0000-\u001f\u007f]/g, "");
    // The editing keys while a TextField has the typing, as letters of
    // Unicode's private use area (the native game's game_ui::keys; Shift's
    // own are 0x10 on): arrows, Home, End, Delete, select all, copy, cut.
    const editKey = (e) => {
      const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || ""), sh = e.shiftKey ? 16 : 0;
      const word = e.altKey || (e.ctrlKey && !mac), toEnd = e.metaKey && mac, cmd = (e.ctrlKey || e.metaKey) && !e.altKey, k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const code = k === "ArrowLeft" ? (toEnd ? 0xE002 : word ? 0xE005 : 0xE000) + sh : k === "ArrowRight" ? (toEnd ? 0xE003 : word ? 0xE006 : 0xE001) + sh
        : k === "Home" ? 0xE002 + sh : k === "End" ? 0xE003 + sh : k === "Delete" ? 0xE004
        : cmd && k === "a" ? 0xE020 : cmd && k === "c" ? 0xE021 : cmd && k === "x" ? 0xE022 : 0;
      return code ? String.fromCharCode(code) : null;
    };
    // A hidden text box that has the keyboard while a game menu's TextField
    // has the typing: a phone shows its keyboard for it, and what phone
    // keyboards and IMEs send without key presses arrives through it. It
    // holds one space, so a Backspace always has something to take away.
    function makeTypist(sink, keys) {
      if (typeof document === "undefined") return null;
      let el = null, composing = false;
      const take = () => {
        const v = el.value;
        if (v === "") sink("\b");
        else if (v !== " ") sink(oneLine(v[0] === " " ? v.slice(1) : v));
        el.value = " ";
        el.setSelectionRange(1, 1);
      };
      const make = () => {
        el = document.createElement("input");
        el.type = "text";
        el.autocomplete = "off";
        el.spellcheck = false;
        el.setAttribute("autocapitalize", "off");
        el.setAttribute("autocorrect", "off");
        el.setAttribute("aria-hidden", "true");
        el.tabIndex = -1;
        // (16px, so a phone doesn't zoom in on it.)
        el.style.cssText = "position:fixed;left:0;top:0;width:1px;height:1px;opacity:0;border:0;padding:0;margin:0;font-size:16px;pointer-events:none;";
        el.value = " ";
        el.addEventListener("compositionstart", () => { composing = true; });
        el.addEventListener("compositionend", () => { composing = false; take(); });
        el.addEventListener("input", () => { if (!composing) take(); });
        el.addEventListener("paste", (e) => { e.preventDefault(); sink(oneLine(e.clipboardData?.getData("text"))); });
        if (keys) { el.addEventListener("keydown", keys[0]); el.addEventListener("keyup", keys[1]); }
        document.body.appendChild(el);
      };
      return {
        // Key presses it has: their letters come through it, not the key.
        has: (e) => el !== null && e.target === el,
        focus(x, y) {
          if (!el) make();
          el.style.left = Math.round(x) + "px";
          el.style.top = Math.round(y) + "px";
          if (document.activeElement !== el) el.focus({ preventScroll: true });
          el.setSelectionRange(1, 1);
        },
        blur() { if (el && document.activeElement === el) el.blur(); },
      };
    }
    // The TextField drawn last frame at (x, y), if any.
    const fieldAt = (list, x, y) => list.some(([fx, fy, fw, fh]) => x >= fx && x < fx + fw && y >= fy && y < fy + fh);
    // Fingers and pens on the screen, by pointer id, in the order they touched.
    let touches = new Map();
    // The same names and hex forms as the native and Flutter games.
    const named = {
      red: "#e53935", green: "#43a047", blue: "#1e88e5", black: "#000000", white: "#ffffff",
      grey: "#9e9e9e", gray: "#9e9e9e", orange: "#fb8c00", yellow: "#fdd835", purple: "#8e24aa",
      pink: "#d81b60", teal: "#00897b", transparent: "#00000000",
    };
    // `theme { ... }`: a game draws with its roles (`"primary"`), in the mode the system shows.
    let themeLight = null, themeDark = null;
    const darkMode = () => typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches;
    // The font game.text draws with (game.font): null is bold monospace.
    let gameFont = null, measurer = null;
    // The functions waiting for a frame's picture (game.snapshot).
    let snapshots = [];
    const giveSnapshot = (canvas) => {
      if (!snapshots.length) return;
      const fs = snapshots;
      snapshots = [];
      let bytes = [];
      try {
        const bin = atob(canvas.toDataURL("image/png").split(",")[1]);
        bytes = new Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      } catch (e) { console.warn("the game's picture could not be read: " + e); }
      // After the frame, as a timer runs (the page then shows what they changed).
      setTimeout(() => { for (const f of fs) timerRun(() => f(bytes.slice())); }, 0);
    };
    const gameFontFiles = new Set();
    const fontCss = (size) => (gameFont ? `${gameFont.weight} ${size}px ${gameFont.family}, system-ui, sans-serif` : `bold ${size}px ui-monospace, Menlo, Consolas, monospace`);
    const themeValue = (k) => {
      const d = darkMode() && themeDark && themeDark[k] !== undefined && themeDark[k] !== null ? themeDark[k] : undefined;
      const v = d !== undefined ? d : themeLight ? themeLight[k] : undefined;
      return v === undefined || v === null ? null : v;
    };
    const role = (c) => (typeof c === "string" && c[0] !== "#" && (themeLight || themeDark) && typeof themeValue(c) === "string" ? themeValue(c) : null);
    // A colour as "#rrggbb(aa)": a role, a name or hex; `"surface/50"` at 50% opacity.
    const unknownSaid = new Set();
    const col = (c) => {
      if (typeof c !== "string") return "#fff";
      const slash = c.lastIndexOf("/");
      if (slash > 0) {
        const pct = parseFloat(c.slice(slash + 1));
        if (!Number.isNaN(pct)) {
          let h = col(c.slice(0, slash).trim()).slice(1);
          if (h.length === 3 || h.length === 4) h = [...h].map((x) => x + x).join("");
          const a = (h.length === 8 ? parseInt(h.slice(6), 16) / 255 : 1) * Math.min(Math.max(pct / 100, 0), 1);
          return "#" + h.slice(0, 6) + Math.round(a * 255).toString(16).padStart(2, "0");
        }
      }
      const r = role(c) ?? c;
      const v = named[r.toLowerCase()] || (r[0] === "#" ? r : "#" + r);
      if (!/^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(v)) {
        if (!unknownSaid.has(c)) {
          unknownSaid.add(c);
          console.warn("warning: `" + c + "` is neither a colour (\"#rrggbb\", a name) nor a role of the theme" + (themeLight || themeDark ? " (a see-through role is written \"surface/50\")" : ""));
        }
        return "#fff";
      }
      return v;
    };
    // A colour lighter (k > 0, toward white) or darker (k < 0, toward black), as hex.
    const shade = (c, k) => {
      let h = col(c).slice(1);
      if (h.length === 3 || h.length === 4) h = [...h].map((x) => x + x).join("");
      const t = k > 0 ? 255 : 0, a = Math.abs(k);
      const part = (i) => Math.round(parseInt(h.slice(i, i + 2), 16) + (t - parseInt(h.slice(i, i + 2), 16)) * a).toString(16).padStart(2, "0");
      return "#" + part(0) + part(2) + part(4) + h.slice(6);
    };
    // The cursor the game chose (game.cursor): a CSS name, or pictures from
    // its assets with a hot spot and frames a second; the one a menu wants
    // this frame ("pointer" over a button); and the one on show.
    let cursor = { name: "default", pictures: [], hot: [0, 0], fps: 0 }, cursorUi = "", shownCursor = "";
    const cursorAt = (t) => {
      if (cursorUi) return cursorUi;
      const ps = cursor.pictures;
      if (!ps.length) return cursor.name;
      const p = ps[cursor.fps > 0 ? Math.floor(t * cursor.fps) % ps.length : 0];
      return `url("assets/${p}") ${Math.round(cursor.hot[0])} ${Math.round(cursor.hot[1])}, auto`;
    };
    // A debug build's inspector: Alt+Shift+D shows frames a second and the
    // program's top-level values over the game, drawn with its own drawing.
    const inspector = { values: null, shown: false, fps: 0 };
    const drawInspector = (dt) => {
      if (!inspector.values) return;
      const alt = down.has("AltLeft") || down.has("AltRight"), shift = down.has("ShiftLeft") || down.has("ShiftRight");
      if (pressed.has("KeyD") && alt && shift) inspector.shown = !inspector.shown;
      if (dt > 0) inspector.fps = inspector.fps ? inspector.fps * 0.9 + (1 / dt) * 0.1 : 1 / dt;
      if (!inspector.shown) return;
      const one = (v) => { const t = show(v).replace(/\n/g, " "); return [...t].length > 40 ? [...t].slice(0, 39).join("") + "\u2026" : t; };
      const lines = [Math.round(inspector.fps) + " frames a second"];
      const vals = inspector.values();
      if (vals && typeof vals === "object") for (const [k, v] of Object.entries(vals)) lines.push(k + " = " + one(v));
      api.rect(8, 8, 300, 14 + 18 * lines.length, "#1c1c21e0");
      lines.forEach((t, n) => api.text(t, 16, 15 + 18 * n, 13, n === 0 ? "#d0bcff" : "#eeeef2"));
    };
    function run(title, width, height, frame) {
      if (typeof document === "undefined") panic("a game needs a window or a browser: run it with `damn run` or `--target web`");
      restoreKept();
      fill = !(width > 0) && !(height > 0);
      [W, H] = fill ? fillSize(innerWidth, innerHeight) : [width, height];
      document.title = String(title);
      const canvas = document.createElement("canvas");
      canvas.style.cssText = fill
        ? "width:100vw;height:100dvh;display:block;touch-action:none;outline:none"
        : `width:${W}px;height:${H}px;max-width:100vw;max-height:100vh;object-fit:contain;display:block;margin:auto;touch-action:none`;
      canvas.tabIndex = 0;
      document.body.style.cssText = "margin:0;background:#000;display:grid;place-items:center;min-height:100vh;overflow:hidden";
      // (The build's first draw, there until now, makes way for the game.)
      const host = document.getElementById("app");
      if (host) host.replaceChildren(canvas); else document.body.appendChild(canvas);
      canvas.focus();
      ctx = canvas.getContext("2d");
      // The canvas holds the screen's pixels (sharp on a phone); drawing is
      // in game pixels. A filling game follows the page as it turns or is
      // resized.
      const fit = () => {
        const ratio = globalThis.devicePixelRatio || 1;
        let k;
        if (fill) {
          const r = canvas.getBoundingClientRect();
          [W, H, k] = fillSize(r.width || innerWidth, r.height || innerHeight);
        } else {
          const r = canvas.getBoundingClientRect();
          k = Math.min(r.width / W, r.height / H) || 1;
        }
        scale = k;
        const pw = Math.max(1, Math.round(W * (fill ? k : 1) * ratio)), ph = Math.max(1, Math.round(H * (fill ? k : 1) * ratio));
        if (canvas.width !== pw || canvas.height !== ph) {
          canvas.width = pw; canvas.height = ph;
          ctx.setTransform(pw / W, 0, 0, ph / H, 0, 0);
          // Pixel art stays crisp when scaled, as on every target.
          ctx.imageSmoothingEnabled = false;
        }
      };
      fit();
      const key = (e) => e.code || e.key;
      const wake = () => {
        if (typeof AudioContext === "undefined") return;
        audioOn();
        if (audio.state === "suspended") audio.resume();
        // Videos started before the first touch play without sound: now
        // they may have it.
        for (const v of videos.values()) v.muted = false;
      };
      addEventListener("keydown", wake);
      addEventListener("pointerdown", wake);
      typist = makeTypist((t) => { typed += t; });
      addEventListener("keydown", (e) => {
        // (In the hidden text box, letters and Backspace come as its input.)
        const inField = typist && typist.has(e);
        const edit = typing && !e.isComposing ? editKey(e) : null;
        if (edit) { typed += edit; e.preventDefault(); }
        else if (e.isComposing || e.keyCode === 229) {}
        else if (e.key === "Enter") typed += "\n";
        else if (inField) {}
        else if (e.key === "Backspace") typed += "\b";
        else if ([...e.key].length === 1 && !e.ctrlKey && !e.metaKey) typed += e.key;
        syncMods(e);
        if (!down.has(key(e))) pressed.add(key(e));
        down.add(key(e));
        if (!inField && (e.code.startsWith("Arrow") || e.code === "Space")) e.preventDefault();
      });
      // Pasted while a TextField has the typing but not the hidden box.
      addEventListener("paste", (e) => { if (typing && !(typist && typist.has(e))) typed += oneLine(e.clipboardData?.getData("text")); });
      addEventListener("keyup", (e) => { down.delete(key(e)); syncMods(e); });
      // The event says which modifiers are held: a Ctrl let go while the
      // page wasn't looking (or never seen going down) is put right.
      const syncMods = (e) => {
        for (const [flag, l, r] of [["ctrlKey", "ControlLeft", "ControlRight"], ["shiftKey", "ShiftLeft", "ShiftRight"], ["altKey", "AltLeft", "AltRight"], ["metaKey", "MetaLeft", "MetaRight"]]) {
          if (e[flag] && !down.has(l) && !down.has(r)) { down.add(l); pressed.add(l); }
          if (!e[flag] && e.code !== l && e.code !== r) { down.delete(l); down.delete(r); }
        }
      };
      // Keys held when the page loses the keyboard would stay down for ever.
      addEventListener("blur", () => down.clear());
      // Where a pointer is, in game pixels. A finger that isn't the first
      // one on the screen moves only its touch, not the mouse.
      const at = (e) => {
        // The picture is fitted inside the element (object-fit: contain), with
        // bars where the window's shape differs from the game's: map the
        // pointer to the picture, not to the element's box.
        const r = canvas.getBoundingClientRect();
        const s = Math.min(r.width / W, r.height / H) || 1;
        const ox = r.left + (r.width - W * s) / 2, oy = r.top + (r.height - H * s) / 2;
        const p = [(e.clientX - ox) / s, (e.clientY - oy) / s];
        if (e.pointerType !== "mouse") {
          if (touches.has(e.pointerId) || e.type === "pointerdown") touches.set(e.pointerId, p);
          if (touches.size && touches.keys().next().value !== e.pointerId) return false;
        }
        [mx, my] = p;
        return true;
      };
      const up = (e) => {
        const first = !touches.size || touches.keys().next().value === e.pointerId;
        touches.delete(e.pointerId);
        if (first) mdown = false;
      };
      canvas.addEventListener("pointerdown", (e) => { if (at(e)) { mdown = true; mpressed = true; } if (e.pointerType === "mouse") { if (!mbuttons.has(e.button)) mbpressed.add(e.button); mbuttons.add(e.button); } try { canvas.setPointerCapture(e.pointerId); } catch {} });
      // Each mouse button (0 left, 1 middle, 2 right, 3 back, 4 forward); the page's menu stays away.
      canvas.addEventListener("pointerup", (e) => {
        if (e.pointerType === "mouse") mbuttons.delete(e.button);
        // A tap on a TextField: the keyboard comes up (a phone shows it only
        // for a focus made during the tap).
        if (typist) { if (fieldAt(fields, mx, my)) typist.focus(e.clientX, e.clientY); else typist.blur(); }
      });
      canvas.addEventListener("contextmenu", (e) => e.preventDefault());
      // In lines (a page's pixels at about 20 a line), down positive; the page doesn't scroll.
      canvas.addEventListener("wheel", (e) => { e.preventDefault(); wheel += e.deltaMode === 1 ? e.deltaY : e.deltaMode === 2 ? e.deltaY * 20 : e.deltaY / 20; }, { passive: false });
      canvas.addEventListener("pointermove", at);
      canvas.addEventListener("pointerup", up);
      canvas.addEventListener("pointercancel", up);
      // Files dragged in from the computer: held over it, then dropped
      // (a page has no paths: a file's name and size, and where it landed).
      const dropAt = (e) => {
        const r = canvas.getBoundingClientRect();
        const s = Math.min(r.width / W, r.height / H) || 1;
        mx = (e.clientX - (r.left + (r.width - W * s) / 2)) / s;
        my = (e.clientY - (r.top + (r.height - H * s) / 2)) / s;
      };
      const carries = (e) => [...(e.dataTransfer?.types || [])].includes("Files");
      canvas.addEventListener("dragover", (e) => { if (!carries(e)) return; e.preventDefault(); e.dataTransfer.dropEffect = "copy"; dropAt(e); filesOver = Math.max(1, e.dataTransfer.items?.length || 1); });
      canvas.addEventListener("dragleave", () => { filesOver = 0; });
      canvas.addEventListener("drop", (e) => {
        if (!carries(e)) return;
        e.preventDefault();
        dropAt(e);
        filesOver = 0;
        for (const f of e.dataTransfer.files) drops.push({ name: f.name, path: "", size: f.size, x: mx, y: my });
      });
      start = performance.now();
      let last = start;
      const tick = (now) => {
        const dt = Math.min((now - last) / 1000, 0.1);
        last = now;
        fit();
        readPads();
        cursorUi = "";
        fields = [];
        typing = false;
        try {
          frame(dt);
          drawInspector(dt);
          flush3();
          giveSnapshot(canvas);
        } catch (e) {
          // The game stops; the program is told (app.onError).
          report(e);
          return;
        }
        const want = cursorAt((now - start) / 1000);
        if (want !== shownCursor) { canvas.style.cursor = want; shownCursor = want; }
        pressed.clear();
        mpressed = false;
        mbpressed.clear();
        frames++;
        wheel = 0;
        drops = [];
        typed = "";
        // No TextField has the typing: the keyboard goes away.
        if (!typing && typist) typist.blur();
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
      return null;
    }
    // ---------- a game in a box of a page (<Game frame={...}>) ----------
    // Each <Game> view has its own canvas, size and input; while its frame
    // function runs they are the game's (game.width() is its box's width,
    // game.mouseX() is over it), so every game.* call works inside it. One
    // loop draws every <Game> on the page.
    const embeds = new Set();
    let embedLoop = false;
    function embed(canvas, frame) {
      const st = {
        canvas, ctx: canvas.getContext("2d"), frame, W: 1, H: 1, last: performance.now(), cursor: "",
        choice: { name: "default", pictures: [], hot: [0, 0], fps: 0 },
        mx: 0, my: 0, mdown: false, mpressed: false, wheel: 0, mbuttons: new Set(), mbpressed: new Set(),
        down: new Set(), pressed: new Set(), typed: "", fields: [], typing: false, typist: null, touches: new Map(),
      };
      canvas.tabIndex = 0;
      // (A finger that isn't the first one on it moves only its touch, not
      // the mouse, as in a whole game.)
      const at = (e) => {
        const r = canvas.getBoundingClientRect(), p = [e.clientX - r.left, e.clientY - r.top];
        if (e.pointerType !== "mouse") {
          if (st.touches.has(e.pointerId) || e.type === "pointerdown") st.touches.set(e.pointerId, p);
          if (st.touches.size && st.touches.keys().next().value !== e.pointerId) return false;
        }
        [st.mx, st.my] = p;
        return true;
      };
      canvas.addEventListener("pointerdown", (e) => {
        if (at(e)) { st.mdown = true; st.mpressed = true; }
        if (e.pointerType === "mouse") { if (!st.mbuttons.has(e.button)) st.mbpressed.add(e.button); st.mbuttons.add(e.button); }
        canvas.focus({ preventScroll: true });
        try { canvas.setPointerCapture(e.pointerId); } catch {}
      });
      canvas.addEventListener("pointermove", at);
      const up = (e) => {
        const first = !st.touches.size || st.touches.keys().next().value === e.pointerId;
        st.touches.delete(e.pointerId);
        if (first) st.mdown = false;
        if (e.pointerType === "mouse") st.mbuttons.delete(e.button);
      };
      canvas.addEventListener("pointerup", up);
      canvas.addEventListener("pointercancel", up);
      canvas.addEventListener("contextmenu", (e) => e.preventDefault());
      canvas.addEventListener("wheel", (e) => { e.preventDefault(); st.wheel += e.deltaMode === 1 ? e.deltaY : e.deltaMode === 2 ? e.deltaY * 20 : e.deltaY / 20; }, { passive: false });
      // Keys while it has the focus (a click gives it).
      const key = (e) => e.code || e.key;
      const keyDown = (e) => {
        const inField = st.typist && st.typist.has(e);
        const edit = st.typing && !e.isComposing ? editKey(e) : null;
        if (edit) { st.typed += edit; e.preventDefault(); }
        else if (e.isComposing || e.keyCode === 229) {}
        else if (e.key === "Enter") st.typed += "\n";
        else if (inField) {}
        else if (e.key === "Backspace") st.typed += "\b";
        else if ([...e.key].length === 1 && !e.ctrlKey && !e.metaKey) st.typed += e.key;
        if (!st.down.has(key(e))) st.pressed.add(key(e));
        st.down.add(key(e));
        if (!inField && (e.code.startsWith("Arrow") || e.code === "Space")) e.preventDefault();
      };
      const keyUp = (e) => st.down.delete(key(e));
      canvas.addEventListener("keydown", keyDown);
      canvas.addEventListener("keyup", keyUp);
      // While its TextField has the typing, the keys go to the hidden box.
      st.typist = makeTypist((t) => { st.typed += t; }, [keyDown, keyUp]);
      canvas.addEventListener("paste", (e) => { if (st.typing) st.typed += oneLine(e.clipboardData?.getData("text")); });
      canvas.addEventListener("pointerup", (e) => { if (st.typist) { if (fieldAt(st.fields, st.mx, st.my)) st.typist.focus(e.clientX, e.clientY); else st.typist.blur(); } });
      canvas.addEventListener("blur", () => st.down.clear());
      embeds.add(st);
      if (!start) start = performance.now();
      if (!embedLoop) { embedLoop = true; requestAnimationFrame(embedTick); }
      gpuTry(st);
      return st;
    }

    // ---------- a <Game> view drawn with WebGPU ----------
    // Where the build made the renderer (gpu/view.js, the game runtime as
    // WebAssembly) and the browser has WebGPU, the first view's frames run
    // on the renderer's canvas, put in place of the view's own (right after
    // it, with its class and style, so what comes after stays on top): its
    // game.* calls go there. Until it runs, and if it can't, the 2D canvas draws.
    let gpuView = null, gpuMod = null, gpuOn = false;
    // What the program set up in the renderer (game.material, game.preload),
    // by name. A program that makes its materials once, behind a variable,
    // finds them in the WebGPU renderer when it takes over from the canvas
    // (a view's first frames), and again after a dev reload, which brings
    // that variable back.
    const setupMade = new Map();
    const gpuLocal = new Set(["_setup", "_setupAgain", "_embed", "_draw", "inspect", "run", "sound", "tone", "snapshot", "ui", "uiLayout", "component", "theme"]);
    // (What the renderer itself refuses is thrown as text, and kept here:
    // the view goes back to its 2D canvas, which draws it or reports it.)
    let gpuFault = null;
    const gpuCall = (name, args) => {
      const sent = JSON.stringify(args.map((x) => (x === undefined ? null : x)));
      try { return JSON.parse(gpuMod.ely_game(name, sent) ?? "null"); } catch (e) { gpuFault = e; throw e; }
    };
    let gpuThemed = null;
    // A file's bytes for the renderer, which reads PNG and JPEG: the browser
    // makes a PNG of its other pictures.
    const forGpu = async (name, file) => {
      if (/\.(webp|gif|bmp|avif)$/i.test(name)) {
        try {
          const img = await createImageBitmap(file), c = document.createElement("canvas");
          c.width = img.width; c.height = img.height;
          c.getContext("2d").drawImage(img, 0, 0);
          file = (await new Promise((done) => c.toBlob(done))) ?? file;
        } catch {} // (Not a picture: the renderer says so when it's drawn.)
      }
      return new Uint8Array(await file.arrayBuffer());
    };
    function gpuTry(st) {
      if (gpuView || typeof globalThis.__elyGpu !== "string" || typeof navigator === "undefined" || !navigator.gpu || typeof document === "undefined") return;
      gpuView = st;
      const c = document.createElement("canvas");
      c.$elyOver = true;
      c.style.display = "none";
      // Right after the view's canvas, laid out as it is (its class and the
      // style the page gives it); once running, the view's canvas is hidden.
      const place = () => {
        const d = st.canvas, p = d.parentElement;
        if (!p) return false;
        if (c.parentElement !== p) {
          if (c.parentElement) c.parentElement.$elyOvers = Math.max(0, (c.parentElement.$elyOvers || 1) - 1);
          p.$elyOvers = (p.$elyOvers || 0) + 1;
        }
        if (d.nextSibling !== c) d.after(c);
        if (st.gpu) {
          const css = d.style.cssText.replace(/(^|;)\s*display:\s*none\s*;?/, "$1");
          if (c.className !== d.className) c.className = d.className;
          if (c.style.cssText !== css) c.style.cssText = css;
          if (d.style.display !== "none") d.style.display = "none";
        } else {
          // Until its first frame is done: the view's size, unseen, while
          // the 2D canvas stays (compiling the GPU's programs takes a while).
          const r = d.getBoundingClientRect();
          c.style.cssText = `position:fixed;left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px;margin:0;opacity:0;pointer-events:none`;
        }
        return true;
      };
      const back = (why) => {
        if (why) console.warn("the <Game> view draws on a 2D canvas: " + why);
        if (c.parentElement) c.parentElement.$elyOvers = Math.max(0, (c.parentElement.$elyOvers || 1) - 1);
        st.canvas.style.display = "";
        c.remove();
        st.gpu = false;
        if (!embeds.has(st) && st.canvas.isConnected) { embeds.add(st); st.last = performance.now(); if (!embedLoop) { embedLoop = true; requestAnimationFrame(embedTick); } }
      };
      (async () => {
        // The names in the assets folder. A file is fetched when the
        // renderer first asks for it (drawn, game.loaded, game.preload).
        const listed = fetch(new URL("gpu/assets.json", document.baseURI)).then((r) => (r.ok ? r.json() : null)).then((l) => l && new Set(l)).catch(() => null);
        const m = await import(new URL(globalThis.__elyGpu, document.baseURI).href);
        await m.default();
        m.ely_wanted();
        const all = await listed;
        const give = async (n) => {
          if (all && !all.has(n)) return m.ely_no_asset(n);
          // One the 2D canvas is fetching comes from the browser's cache then.
          const img = images.get(n);
          if (img && !img.complete) await new Promise((done) => { img.addEventListener("load", done); img.addEventListener("error", done); });
          const url = assetUrl("assets/" + n);
          for (let tries = 0; ; tries++) {
            let r;
            try {
              // (A name with its version never changes: the cached one will do.)
              r = await fetch(url, url.includes("?v=") ? { cache: "force-cache" } : undefined);
              if (r.ok) return m.ely_asset(n, await forGpu(n, await r.blob()));
            } catch {}
            // No connection, or the server is busy: again in a moment.
            if (tries >= 4 || (r && !r.ok && r.status < 500 && r.status !== 429)) return m.ely_no_asset(n);
            await new Promise((done) => setTimeout(done, 1000 * 2 ** tries));
          }
        };
        const wanted = () => { for (const n of m.ely_wanted()) give(n); };
        // What the 2D canvas shows by now goes to the renderer before it
        // takes over, so nothing seen goes missing; the canvas draws on.
        const given = new Set();
        for (;;) {
          const shown = [...images].filter(([n, img]) => img.complete && img.naturalWidth && !/^(blob|data):/.test(img.src)).map(([n]) => n);
          for (const [n, model] of models) if (model) shown.push(n);
          const more = shown.filter((n) => !given.has(n));
          if (!more.length) break;
          for (const n of more) given.add(n);
          await Promise.all(more.map(give));
        }
        gpuMod = m;
        if (!place()) return back("");
        // Kept over the view each frame (a redraw may move or rebuild its parent).
        const keep = () => {
          // (Given up on: back() took it off the page for good.)
          if (st.gpu === false) return;
          if (st.canvas.isConnected) place();
          requestAnimationFrame(keep);
        };
        requestAnimationFrame(keep);
        const step = (dt) => {
          if (!st.canvas.isConnected) return;
          // Running: the renderer draws from here on. The view's own canvas
          // keeps its last frame until the renderer's first is done.
          embeds.delete(st);
          // The theme in the mode the page shows, sent again when it changes
          // (its colour roles, "primary" and the rest, draw on the GPU too).
          const shown = Object.assign({}, themeLight || {}, darkMode() && themeDark ? Object.fromEntries(Object.entries(themeDark).filter(([, v]) => v != null)) : {});
          const themed = JSON.stringify(shown);
          if (themed !== gpuThemed && m.ely_theme) { gpuThemed = themed; m.ely_theme(themed); }
          gpuOn = true;
          try {
            // The renderer's setup the program made before WebGPU took over
            // (its materials and preloads, on the canvas's first frames, or
            // before a dev reload) goes to the GPU before its first frame.
            if (!st.setupSent) { st.setupSent = true; for (const [k, a] of [...setupMade.values()]) api[k](...a); }
            st.frame(dt);
          } catch (e) {
            if (gpuFault !== null && e === gpuFault) { gpuFault = null; throw e; }
            // The view stops with its last picture, as on a 2D canvas.
            st.ended = true;
            report(e);
            throw e;
          } finally { gpuOn = false; wanted(); }
        };
        if (!m.ely_view(c, step)) return back("");
        // The first frame is done: the renderer's canvas takes the view's place.
        const swap = () => {
          if (st.gpu === false) return;
          if (!m.ely_drawn()) return void requestAnimationFrame(swap);
          st.gpu = true;
          place();
        };
        requestAnimationFrame(swap);
        const watch = () => {
          if (st.ended) return;
          const s = m.ely_view_state();
          if (s.startsWith("failed") || s.startsWith("stopped")) return back(s.replace(/^\w+: /, ""));
          if (c.isConnected) setTimeout(watch, 250);
        };
        watch();
      })().catch((e) => back(String(e && e.message || e)));
    }
    function embedTick(now) {
      for (const st of [...embeds]) {
        // A view taken off the page stops.
        if (!st.canvas.isConnected) { if (st.seen) embeds.delete(st); continue; }
        st.seen = true;
        const r = st.canvas.getBoundingClientRect(), ratio = globalThis.devicePixelRatio || 1;
        st.W = Math.max(1, Math.round(r.width)); st.H = Math.max(1, Math.round(r.height));
        const pw = Math.round(st.W * ratio), ph = Math.round(st.H * ratio);
        if (st.canvas.width !== pw || st.canvas.height !== ph) {
          st.canvas.width = pw; st.canvas.height = ph;
          st.ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
          st.ctx.imageSmoothingEnabled = false;
        }
        const dt = Math.min((now - st.last) / 1000, 0.1);
        st.last = now;
        // The game's state becomes this view's while its frame runs.
        const saved = [ctx, W, H, scale, fill, cursor, mx, my, mdown, mpressed, wheel, mbuttons, mbpressed, down, pressed, typed, fields, typing, typist, touches];
        st.fields = [];
        [ctx, W, H, scale, fill, cursor] = [st.ctx, st.W, st.H, 1, false, st.choice];
        [mx, my, mdown, mpressed, wheel, mbuttons, mbpressed, down, pressed, typed] = [st.mx, st.my, st.mdown, st.mpressed, st.wheel, st.mbuttons, st.mbpressed, st.down, st.pressed, st.typed];
        [fields, typing, typist, touches] = [st.fields, false, st.typist, st.touches];
        cursorUi = "";
        try {
          readPads();
          st.frame(dt);
          flush3();
          giveSnapshot(st.canvas);
        } catch (e) {
          // This view stops; the program is told (app.onError).
          embeds.delete(st);
          report(e);
        } finally {
          const want = cursorAt((now - start) / 1000);
          if (want !== st.cursor) { st.canvas.style.cursor = want; st.cursor = want; }
          // What the frame changed: its cursor, and a click a menu used up.
          st.choice = cursor; st.mpressed = mpressed; st.typing = typing;
          [ctx, W, H, scale, fill, cursor, mx, my, mdown, mpressed, wheel, mbuttons, mbpressed, down, pressed, typed, fields, typing, typist, touches] = saved;
        }
        if (!st.typing && st.typist) st.typist.blur();
        st.pressed.clear(); st.mpressed = false; st.mbpressed.clear(); st.wheel = 0; st.typed = "";
      }
      frames++;
      if (embeds.size) requestAnimationFrame(embedTick); else embedLoop = false;
    }
    // ---------- 3D (decision 35) ----------
    // The same sums as the native runtime (damn-rt/src/game3d.rs): each
    // shape is lit flat and put through the camera here. A canvas has no
    // depth buffer, so a frame's triangles are drawn far to near.
    // How much of a lamp's light goes towards `l` (the way to it): all for
    // a lamp (no aim); for a spot, all in its cone, fading over its outer part.
    const cone = (aim, l) => {
      if (!aim) return 1;
      const t = Math.min(1, Math.max(0, (-(aim[0] * l[0] + aim[1] * l[1] + aim[2] * l[2]) - aim[3]) / Math.max(1e-4, (1 - aim[3]) * 0.3)));
      return t * t * (3 - 2 * t);
    };
    const scene = { eye: [0, 2, 6], look: [0, 0, 0], fov: 60, light: norm3([0.5, 1, 0.3]), ambient: 0.35, tint: [1, 1, 1], lights: [], lamps: [], shadows: false, planes: [], casters: [], blockers: [], flats: [] };
    let tris3 = [];
    const models = new Map();
    // Physically based shine, after Bevy's bevy_pbr (MIT or Apache-2.0), as
    // game_window.rs's shader works it: GGX, Smith visibility, Schlick's Fresnel.
    function pbrShine(n, v, l, a, f0, nv) {
      const h = norm3([l[0] + v[0], l[1] + v[1], l[2] + v[2]]);
      const nl = Math.max(0, dot3(n, l)), nh = Math.max(0, dot3(n, h)), lh = Math.max(0, dot3(l, h));
      const k = a / (1 - nh * nh + nh * nh * a * a), D = (k * k) / Math.PI;
      const a2 = a * a, V = 0.5 / (nl * Math.sqrt((nv - a2 * nv) * nv + a2) + nv * Math.sqrt((nl - a2 * nl) * nl + a2) || 1e-6);
      const f90 = Math.min(1, Math.max(0, (f0[0] + f0[1] + f0[2]) * 16.5)), p5 = (1 - lh) ** 5;
      return f0.map((f) => Math.PI * D * V * (f + (f90 - f) * p5) * nl);
    }
    // The share of the surroundings a surface reflects (Karis's fit, Bevy's EnvBRDFApprox).
    function envBrdf(f0, rough, nv) {
      const r = [-1 * rough + 1, -0.0275 * rough + 0.0425, -0.572 * rough + 1.04, 0.022 * rough - 0.04];
      const a004 = Math.min(r[0] * r[0], Math.pow(2, -9.28 * nv)) * r[0] + r[1];
      const x = Math.max(0.00005, -1.04 * a004 + r[2]), y = Math.max(0.00005, 1.04 * a004 + r[3]);
      return f0.map((f) => f * x + y);
    }
    // game.push, game.translate, game.rotate, game.scaleBy and game.pop: where
    // the shapes drawn next go. A 3-by-4 matrix (rows x, y, z; the last
    // column is the move), and the ones game.push kept.
    const SAME3 = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
    let xf = SAME3, xfKept = [];
    const then3 = (m, by) => {
      const o = new Array(12).fill(0);
      for (let r = 0; r < 3; r++) for (let c = 0; c < 4; c++) {
        let v = c === 3 ? m[r * 4 + 3] : 0;
        for (let k = 0; k < 3; k++) v += m[r * 4 + k] * by[k * 4 + c];
        o[r * 4 + c] = v;
      }
      return o;
    };
    const turned3 = () => xf.some((v, i) => v !== SAME3[i]);
    const at3 = (p) => [0, 1, 2].map((r) => xf[r * 4] * p[0] + xf[r * 4 + 1] * p[1] + xf[r * 4 + 2] * p[2] + xf[r * 4 + 3]);
    // Triangles where the transform puts them; normals turn by the inverse
    // transpose (a shape stretched one way stays lit rightly), and a mirror
    // keeps the faces' order outward.
    function placed3(tris) {
      if (!turned3()) return tris;
      const e = (r, c) => xf[r * 4 + c];
      const co = [
        [e(1, 1) * e(2, 2) - e(1, 2) * e(2, 1), e(1, 2) * e(2, 0) - e(1, 0) * e(2, 2), e(1, 0) * e(2, 1) - e(1, 1) * e(2, 0)],
        [e(0, 2) * e(2, 1) - e(0, 1) * e(2, 2), e(0, 0) * e(2, 2) - e(0, 2) * e(2, 0), e(0, 1) * e(2, 0) - e(0, 0) * e(2, 1)],
        [e(0, 1) * e(1, 2) - e(0, 2) * e(1, 1), e(0, 2) * e(1, 0) - e(0, 0) * e(1, 2), e(0, 0) * e(1, 1) - e(0, 1) * e(1, 0)],
      ];
      const det = e(0, 0) * co[0][0] + e(0, 1) * co[0][1] + e(0, 2) * co[0][2], sg = Math.sign(det) || 1;
      const turn = (v) => norm3([0, 1, 2].map((r) => (co[r][0] * v[0] + co[r][1] * v[1] + co[r][2] * v[2]) * sg));
      const flip = (xs) => (det < 0 ? [xs[0], xs[2], xs[1]] : xs);
      return tris.map((t) => ({ ...t, p: flip(t.p.map(at3)), uv: t.uv ? flip(t.uv) : t.uv, n: t.n ? flip(t.n.map(turn)) : t.n }));
    }
    function transform3(name, a) {
      let by;
      if (name === "push") { xfKept.push(xf); return; }
      if (name === "pop") { xf = xfKept.pop() || SAME3; return; }
      if (name === "translate") by = [1, 0, 0, num(a[0], 0), 0, 1, 0, num(a[1], 0), 0, 0, 1, num(a[2], 0)];
      if (name === "scaleBy") { const x = num(a[0], 1), y = a.length > 1 ? num(a[1], 1) : x, z = a.length > 2 ? num(a[2], 1) : x; by = [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0]; }
      if (name === "rotate") {
        // About x, then y, then z (radians); y turns it as a shape's spin does.
        const [sx, cx, sy, cy, sz, cz] = [Math.sin(num(a[0], 0)), Math.cos(num(a[0], 0)), Math.sin(num(a[1], 0)), Math.cos(num(a[1], 0)), Math.sin(num(a[2], 0)), Math.cos(num(a[2], 0))];
        by = then3([cz, -sz, 0, 0, sz, cz, 0, 0, 0, 0, 1, 0], then3([cy, 0, sy, 0, 0, 1, 0, 0, -sy, 0, cy, 0], [1, 0, 0, 0, 0, cx, -sx, 0, 0, sx, cx, 0]));
      }
      xf = then3(xf, by);
    }
    function norm3(a) { const l = Math.hypot(a[0], a[1], a[2]); return l === 0 ? [0, 1, 0] : [a[0] / l, a[1] / l, a[2] / l]; }
    const sub3 = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    const cross3 = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    const dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    function cameraMatrix() {
      const { eye, look, fov } = scene;
      const f = norm3(sub3(look, eye));
      const up = Math.abs(f[0]) < 1e-4 && Math.abs(f[2]) < 1e-4 ? [0, 0, -1] : [0, 1, 0];
      const s = norm3(cross3(f, up)), u = cross3(s, f);
      const view = [[s[0], s[1], s[2], -dot3(s, eye)], [u[0], u[1], u[2], -dot3(u, eye)], [-f[0], -f[1], -f[2], dot3(f, eye)], [0, 0, 0, 1]];
      const vp = viewport3;
      const near = 0.1, far = 1000, t = 1 / Math.tan((fov * Math.PI / 180) / 2), aspect = vp ? vp[2] / vp[3] : H > 0 ? W / H : 1;
      const proj = [[t / aspect, 0, 0, 0], [0, t, 0, 0], [0, 0, far / (near - far), (near * far) / (near - far)], [0, 0, -1, 0]];
      const m = proj.map((row) => [0, 1, 2, 3].map((c) => row.reduce((sum, x, k) => sum + x * view[k][c], 0)));
      // In a viewport: clip space moved and scaled onto that part of the screen (as game3d.rs).
      if (vp && W > 0 && H > 0) {
        const sx = vp[2] / W, tx = (2 * vp[0] + vp[2]) / W - 1, sy = vp[3] / H, ty = 1 - (2 * vp[1] + vp[3]) / H;
        m[0] = m[0].map((v, k) => sx * v + tx * m[3][k]);
        m[1] = m[1].map((v, k) => sy * v + ty * m[3][k]);
      }
      return m;
    }
    // Where a place in 3D is on the screen (game.project), in game pixels.
    function project3(p) {
      const { eye, look, fov } = scene, f = norm3(sub3(look, eye));
      const up = Math.abs(f[0]) < 1e-4 && Math.abs(f[2]) < 1e-4 ? [0, 0, -1] : [0, 1, 0];
      const s = norm3(cross3(f, up)), u = cross3(s, f), d = sub3(p, eye), far = dot3(d, f);
      const [vx, vy, vw, vh] = viewport3 || [0, 0, W, H], t = 1 / Math.tan((fov * Math.PI) / 360);
      if (!(far > 0.1) || !(vh > 0)) return { x: vx + vw / 2, y: vy + vh / 2, visible: false };
      const x = vx + vw / 2 + (dot3(d, s) * t * vh) / (2 * far), y = vy + vh / 2 - (dot3(d, u) * t * vh) / (2 * far);
      return { x, y, visible: x >= vx && x <= vx + vw && y >= vy && y <= vy + vh };
    }
    // Where 3D goes (game.viewport): x, y, w, h in game pixels, or null for all of the game.
    let viewport3 = null;
    // The 3D picture goes on the canvas cut to the viewport.
    const clip3 = (canvas) => {
      if (!viewport3 || !(W > 0)) return;
      const k = canvas.width / W, q = canvas.height / H;
      ctx.beginPath();
      ctx.rect(viewport3[0] * k, viewport3[1] * q, viewport3[2] * k, viewport3[3] * q);
      ctx.clip();
    };
    const rgb = (c) => {
      let h = col(c ?? "#cccccc").slice(1);
      if (h.length === 3) h = [...h].map((x) => x + x).join("");
      return [0, 2, 4, 6].map((i) => (i < h.length ? parseInt(h.slice(i, i + 2), 16) : 255));
    };
    // A light's colour, 0 to 1 each: white unless one is given.
    const tint = (c) => (typeof c === "string" ? rgb(c).slice(0, 3).map((v) => v / 255) : [1, 1, 1]);
    // A colour argument that names a picture covers the shape with it.
    const isPicture = (c) => typeof c === "string" && /\.(png|jpe?g|bmp|gif|webp)$/i.test(c);
    // Materials (game.material): a name that paints with a colour or a
    // picture, how often it repeats, and its surface (game3d.rs's Material).
    const materials = new Map();
    const matOf = (c) => (typeof c === "string" ? materials.get(c) : undefined);
    // How many times a picture goes across `len` metres (game3d.rs's times).
    const times = (len, repeat) => (repeat > 0 ? len / repeat : 1);
    // The sky's colour (the clear colour), which smooth surfaces reflect.
    let sky3 = [0.6, 0.75, 0.9];
    // Triangles are {p: three corners, uv: where each is on the picture}.
    // A closed shape gives its middle: faces turned away from the eye are left out.
    // `own` is a model part's own colour (0–255) and picture, for no `c`.
    // `opts.ground`: lit as the ground under shadows (see shine); `opts.key`: where
    // the triangles go in the far-to-near order (a shadow's, just after its
    // piece of the plane).
    function emit(tris, c, mid, own, opts) {
      if (!ctx) return;
      const m = cameraMatrix();
      const mat = matOf(c);
      const img = own ? own.img : mat ? (mat.picture ? picture(mat.picture) : null) : isPicture(c) ? picture(c) : null;
      const [r, g, b, a] = own ? own.rgba : mat ? mat.rgba : isPicture(c) ? [204, 204, 204, 255] : rgb(c);
      const rough = mat ? mat.roughness : 1, metal = mat ? mat.metalness : 0;
      for (const tri of tris) {
        const t = tri.p;
        const n = norm3(cross3(sub3(t[1], t[0]), sub3(t[2], t[0])));
        // A closed shape's face: which way is out of it (lit only from outside).
        let outward = null;
        if (mid) {
          const centre = [0, 1, 2].map((k) => (t[0][k] + t[1][k] + t[2][k]) / 3);
          outward = dot3(n, sub3(centre, mid)) < 0 ? n.map((x) => -x) : n;
          if (dot3(outward, sub3(scene.eye, centre)) <= 0) continue;
        }
        // A rounded shape is lit by its corners' directions; a canvas fills a
        // triangle with one colour, so it takes their average.
        // Each light by how squarely it falls, up to full (game3d.rs's sums).
        // In red, green and blue: each light in its colour.
        // A lamp's light at `at` fades with the square of the way to its reach.
        // On the ground (opts.ground): without the main light inside its
        // shadow, and only the other lights that reach each corner.
        const ground = opts && opts.ground;
        const shine = (d, flat, at) => {
          const by = (l) => (flat ? Math.abs(dot3(d, l)) : Math.max(0, dot3(d, l)));
          // How much of other light (or lamp) k reaches `at`.
          const reaches = (k) => (ground && ground.vis ? visAt(ground.vis, at, k) : 1);
          const main = ground && !ground.main ? 0 : by(scene.light);
          const near = scene.lamps.map(([p, reach, c, aim], k) => {
            const to = sub3(p, at), fade = Math.max(0, 1 - Math.hypot(to[0], to[1], to[2]) / reach);
            const l = norm3(to);
            return [fade > 0 ? fade * fade * by(l) * cone(aim, l) * reaches(scene.lights.length + k) : 0, c];
          });
          const through = scene.lights.map(([l], k) => by(l) * reaches(k));
          return [0, 1, 2].map((ch) => {
            let sum = main * scene.tint[ch];
            scene.lights.forEach(([, s, c], k) => { sum += s * c[ch] * through[k]; });
            for (const [k, c] of near) sum += k * c[ch];
            // Light of its own (a material's "emissive").
            if (mat) sum += mat.emissive[ch];
            // The light from all around: even, or the sky's from above and
            // the ground's from below (game.skyLight).
            const sl = scene.skyLight, a = sl ? sl[2] : scene.ambient;
            const around = sl ? a * (sl[1][ch] + (sl[0][ch] - sl[1][ch]) * (d[1] * 0.5 + 0.5)) : a;
            return around + (1 - a) * Math.min(1, sum);
          });
        };
        let lit = tri.n && !ground
          ? (() => { const each = tri.n.map((d, k) => shine(d, false, t[k])); return [0, 1, 2].map((ch) => (each[0][ch] + each[1][ch] + each[2][ch]) / 3); })()
          : (() => { const each = t.map((p) => (outward && !ground ? shine(outward, false, p) : shine(n, true, p))); return [0, 1, 2].map((ch) => (each[0][ch] + each[1][ch] + each[2][ch]) / 3); })();
        if (opts && opts.unlit) lit = [1, 1, 1];
        // (A card's or a puff's colour goes over its picture.)
        if (opts && opts.over) lit = lit.map((x, k) => x * opts.over[k] / 255);
        // A smooth or metal surface: the shine of each light and the sky in
        // it, for the whole triangle (the GPU's shader works it per pixel).
        if (rough < 1 || metal > 0) {
          const centre = [0, 1, 2].map((k) => (t[0][k] + t[1][k] + t[2][k]) / 3);
          const v = norm3(sub3(scene.eye, centre));
          let d = tri.n && !ground ? norm3([0, 1, 2].map((k) => tri.n[0][k] + tri.n[1][k] + tri.n[2][k])) : n;
          if (dot3(d, v) < 0) d = d.map((x) => -x);
          const base = [r / 255, g / 255, b / 255];
          const f0 = base.map((x) => 0.04 + (x - 0.04) * metal);
          const a = Math.max(rough, 0.089) ** 2, nv = Math.max(1e-4, dot3(d, v));
          const spec = [0, 0, 0];
          const add = (l, k, c3) => { const s = pbrShine(d, v, l, a, f0, nv); for (let ch = 0; ch < 3; ch++) spec[ch] += k * s[ch] * c3[ch]; };
          if (!(ground && !ground.main)) add(scene.light, 1, scene.tint);
          for (const [l, s, c3] of scene.lights) add(l, s, c3);
          for (const [p, reach, c3, aim] of scene.lamps) { const to = sub3(p, centre), fade = Math.max(0, 1 - Math.hypot(...to) / reach); if (fade > 0) add(norm3(to), fade * fade * cone(aim, norm3(to)), c3); }
          const rv = [0, 1, 2].map((k) => 2 * dot3(d, v) * d[k] - v[k]);
          const grey = sky3[0] * 0.3 + sky3[1] * 0.59 + sky3[2] * 0.11;
          const up = Math.min(1, Math.max(0, (rv[1] + 0.25) / 0.6));
          const brdf = envBrdf(f0, rough, nv);
          // As a light on the colour (light × colour + shine), so a picture takes it too.
          lit = [0, 1, 2].map((ch) => {
            const s = (grey + (sky3[ch] - grey) * 0.45) * 1.15, sharp = s * (0.33 + 0.67 * up), env = sharp + (s * 0.7 - sharp) * rough * rough;
            const extra = spec[ch] + env * brdf[ch];
            return lit[ch] * (1 - metal) + extra / Math.max(0.05, base[ch]);
          });
        }
        const whole = t.map((p) => m.map((row) => row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3]));
        // A triangle partly behind the eye is cut at the near plane (so the
        // floor and walls beside you stay); one wholly behind it is left out.
        if (whole.every((q) => q[3] < NEAR)) continue;
        const pieces = whole.every((q) => q[3] >= NEAR) ? [[whole, tri.uv]] : nearCut(whole, tri.uv);
        // Fog (game.fog) over a plain colour, by the triangle's distance from the eye.
        const fogK = (() => {
          if (!scene.fog || img) return 0;
          const mid = [0, 1, 2].map((k) => (t[0][k] + t[1][k] + t[2][k]) / 3);
          return Math.min(1, Math.max(0, (Math.hypot(...sub3(scene.eye, mid)) - scene.fog[1]) / (scene.fog[2] - scene.fog[1])));
        })();
        const lc = (x, k) => { const c = Math.min(255, Math.round(x * lit[k])); return fogK > 0 ? Math.round(c + (scene.fog[0][k] - c) * fogK) : c; };
        const fill = `rgba(${lc(r, 0)},${lc(g, 1)},${lc(b, 2)},${a / 255})`;
        // On a picture, white light darkens it (a black veil); coloured light tints it (multiplied).
        const white = lit[0] === lit[1] && lit[1] === lit[2];
        // The pieces of a cut triangle keep its place in the far-to-near order
        // (sorted on their own, the piece nearest the eye was drawn over what
        // lies on top of it).
        const depth = opts && opts.key != null ? opts.key : Math.max(...pieces.flatMap(([clip]) => clip.map((q) => q[2] / q[3])));
        for (const [clip, uv] of pieces) {
          const pts = clip.map((q) => [((q[0] / q[3] + 1) / 2) * W, ((1 - q[1] / q[3]) / 2) * H]);
          // 1/w at each corner: it changes evenly across the screen, so the
          // depth buffer and the picture's places follow it.
          const iw = clip.map((q) => 1 / q[3]);
          const over = !!(opts && opts.key != null);
          const out = img
            ? { pts, depth, iw, over, img, uv, shade: white ? 1 - lit[0] : 0, tint: white ? null : lit }
            : { pts, depth, iw, over, fill, rgba: [lc(r, 0), lc(g, 1), lc(b, 2), a] };
          // A card is cut out; a puff is see-through, this much at most.
          if (opts && opts.cut) out.cut = true;
          if (opts && opts.soft != null) out.soft = opts.soft;
          // A plane's piece: where it is, so one under a higher plane can be left out.
          if (opts && opts.flat != null) out.flat = [opts.flat, Math.min(t[0][0], t[1][0], t[2][0]), Math.max(t[0][0], t[1][0], t[2][0]), Math.min(t[0][2], t[1][2], t[2][2]), Math.max(t[0][2], t[1][2], t[2][2])];
          tris3.push(out);
        }
      }
    }
    // Where triangles are cut, in front of the eye (clip space's w).
    const NEAR = 0.1;
    // The part of a triangle (corners in clip space, and their picture
    // places) in front of the near plane, as one or two triangles.
    function nearCut(q, uv) {
      const poly = [];
      for (let i = 0; i < 3; i++) {
        const j = (i + 1) % 3, a = q[i], b = q[j], ia = a[3] >= NEAR, ib = b[3] >= NEAR;
        if (ia) poly.push([a, uv ? uv[i] : null]);
        if (ia !== ib) {
          const t = (NEAR - a[3]) / (b[3] - a[3]);
          const p = a.map((v, k) => v + (b[k] - v) * t);
          const u = uv ? [uv[i][0] + (uv[j][0] - uv[i][0]) * t, uv[i][1] + (uv[j][1] - uv[i][1]) * t] : null;
          poly.push([p, u]);
        }
      }
      const out = [];
      for (let k = 1; k + 1 < poly.length; k++) {
        const c = [poly[0], poly[k], poly[k + 1]];
        out.push([c.map((x) => x[0]), uv ? c.map((x) => x[1]) : undefined]);
      }
      return out;
    }
    // Shadows (game.shadows): the same sums as game3d.rs. Triangles that
    // face the light (all of an open model's) are kept to cast this frame.
    function cast(tris, mid, c) {
      // (A material with "shadow": false throws none.)
      if (!scene.shadows || (c != null && matOf(c) && !matOf(c).casts)) return;
      // Other lights and lamps shade the ground through any face, so with
      // them every triangle blocks them.
      // Each shape's, with a ball around them (game3d.rs's Blocker).
      if ((scene.lights.some((l) => !l[4]) || scene.lamps.some((l) => !l[4])) && tris.length) {
        const pts = tris.flatMap((t) => t.p), lo = [0, 1, 2].map((k) => Math.min(...pts.map((p) => p[k]))), hi = [0, 1, 2].map((k) => Math.max(...pts.map((p) => p[k])));
        const centre = [0, 1, 2].map((k) => (lo[k] + hi[k]) / 2);
        const radius = Math.sqrt(Math.max(...pts.map((p) => dot3(sub3(p, centre), sub3(p, centre))))) + 1e-3;
        scene.blockers.push({ tris: tris.map((t) => t.p), centre, radius });
      }
      for (const tri of tris) {
        const t = tri.p;
        if (mid) {
          const n = norm3(cross3(sub3(t[1], t[0]), sub3(t[2], t[0])));
          const centre = [0, 1, 2].map((k) => (t[0][k] + t[1][k] + t[2][k]) / 3);
          const out = dot3(n, sub3(centre, mid)) < 0 ? n.map((x) => -x) : n;
          if (dot3(out, scene.light) <= 0) continue;
        }
        scene.casters.push(t);
      }
    }
    // A rectangle [x0, x1, z0, z1] without the parts inside `cuts`, as rectangles.
    // A cell less the higher planes a shadow's bounds `b` reach.
    function cutsFor(b, cuts, x0, x1, z0, z1, whole) {
      const near = cuts.filter(([a, bb, c, d]) => !(a >= b[1] || bb <= b[0] || c >= b[3] || d <= b[2]));
      return near.length ? rectMinus([x0, x1, z0, z1], near) : whole;
    }
    function rectMinus(rect, cuts) {
      let left = [rect];
      for (const [a, b, c, d] of cuts) {
        const next = [];
        for (const [x0, x1, z0, z1] of left) {
          if (a >= x1 || b <= x0 || c >= z1 || d <= z0) { next.push([x0, x1, z0, z1]); continue; }
          if (a > x0) next.push([x0, a, z0, z1]);
          if (b < x1) next.push([b, x1, z0, z1]);
          const l = Math.max(x0, a), r = Math.min(x1, b);
          if (c > z0) next.push([l, r, z0, c]);
          if (d < z1) next.push([l, r, d, z1]);
        }
        left = next;
        if (!left.length) break;
      }
      return left;
    }
    function clipRect(poly, x0, x1, z0, z1) {
      let out = poly;
      for (const [axis, at, low] of [[0, x0, true], [0, x1, false], [1, z0, true], [1, z1, false]]) {
        if (!out.length) break;
        const inside = (p) => (low ? p[axis] >= at : p[axis] <= at), next = [];
        for (let i = 0; i < out.length; i++) {
          const a = out[i], b = out[(i + 1) % out.length], ia = inside(a), ib = inside(b);
          if (ia) next.push(a);
          if (ia !== ib) { const t = (at - a[axis]) / (b[axis] - a[axis]); next.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]); }
        }
        out = next;
      }
      return out;
    }
    // Whether a triangle of `blockers` is in the way from `at` along `to` (game3d.rs's blocked).
    function blocked(at, to, upto, blockers) {
      for (const b of blockers) {
        const oc = sub3(b.centre, at), k = Math.max(0, dot3(oc, to) / Math.max(1e-12, dot3(to, to)));
        const near = [oc[0] - to[0] * k, oc[1] - to[1] * k, oc[2] - to[2] * k];
        if (dot3(near, near) <= b.radius * b.radius && hits(at, to, upto, b.tris)) return true;
      }
      return false;
    }
    function hits(at, to, upto, tris) {
      for (const t of tris) {
        const e1 = sub3(t[1], t[0]), e2 = sub3(t[2], t[0]), p = cross3(to, e2), det = dot3(e1, p);
        if (Math.abs(det) < 1e-9) continue;
        const s = sub3(at, t[0]), u = dot3(s, p) / det;
        if (u < 0 || u > 1) continue;
        const q = cross3(s, e1), v = dot3(to, q) / det;
        if (v < 0 || u + v > 1) continue;
        const k = dot3(e2, q) / det;
        if (k > 1e-4 && k < upto) return true;
      }
      return false;
    }
    const LIFT = 0.01;
    // The pieces a side a plane's shadows are worked out in (game3d.rs's shadow_grid).
    const shadowGrid = (g) => Math.min(8, Math.max(1, g));
    // How much of other light (or lamp) k reaches `at` on a plane: its
    // piece's corners, blended (game3d.rs's Vis::at).
    function visAt(v, at, k) {
      const g = v.g, corner = (g + 1) * (g + 1), s = v.seen.subarray(k * corner, (k + 1) * corner);
      if (s.length < corner) return 1;
      const u = Math.min(g, Math.max(0, ((at[0] - v.left) / v.w) * g)), w = Math.min(g, Math.max(0, ((v.near - at[2]) / v.d) * g));
      const i = Math.min(g - 1, Math.floor(u)), j = Math.min(g - 1, Math.floor(w)), fu = u - i, fv = w - j, c = (a, b) => s[a * (g + 1) + b];
      return c(i, j) * (1 - fu) * (1 - fv) + c(i + 1, j) * fu * (1 - fv) + c(i + 1, j + 1) * fu * fv + c(i, j + 1) * (1 - fu) * fv;
    }
    // The soft shadows last worked out, and what they were worked out from.
    const visKept = { key: 0, vis: [] };
    // A number for the blockers, the lights and the planes: the same while none of them changes.
    function shadowKey(blockers, planes) {
      let h = 2166136261;
      const mix = (x) => { h = Math.imul(h ^ (Math.round(x * 8192) | 0), 16777619); };
      mix(blockers.length);
      for (const b of blockers) {
        mix(b.tris.length);
        for (const t of b.tris) for (const p of t) { mix(p[0]); mix(p[1]); mix(p[2]); }
      }
      for (const [l, , , , quiet] of scene.lights) { mix(l[0]); mix(l[1]); mix(l[2]); mix(quiet ? 1 : 2); }
      for (const [p, reach, , , quiet] of scene.lamps) { mix(p[0]); mix(p[1]); mix(p[2]); mix(reach); mix(quiet ? 1 : 2); }
      for (const pl of planes) { mix(pl.at[0]); mix(pl.at[1]); mix(pl.at[2]); mix(pl.half[0]); mix(pl.half[1]); mix(pl.g); }
      return (h >>> 0) || 1;
    }
    function shadows3() {
      const { planes, casters, blockers, light } = scene;
      scene.planes = [];
      scene.casters = [];
      scene.blockers = [];
      if (!planes.length || (!casters.length && !blockers.length)) return;
      const m = cameraMatrix();
      const depthOf = (p) => { const q = m.map((row) => row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3]); return q[2] / q[3]; };
      // Just after a plane's piece in the far-to-near order.
      const pieceKey = (x0, x1, z0, z1, h) => {
        const c00 = depthOf([x0, h, z1]), c10 = depthOf([x1, h, z1]), c11 = depthOf([x1, h, z0]), c01 = depthOf([x0, h, z0]);
        return Math.min(Math.max(c00, c10, c11), Math.max(c00, c11, c01));
      };
      // A shadow cell can hold several of the plane's (finer) pieces: after all of them.
      const cellKey = (pl, x0, x1, z0, z1) => {
        const r = Math.max(1, Math.round(pl.g / shadowGrid(pl.g)));
        let key = Infinity;
        for (let a = 0; a < r; a++) for (let b = 0; b < r; b++) {
          const fx0 = x0 + ((x1 - x0) * a) / r, fx1 = x0 + ((x1 - x0) * (a + 1)) / r, fz0 = z0 + ((z1 - z0) * b) / r, fz1 = z0 + ((z1 - z0) * (b + 1)) / r;
          key = Math.min(key, pieceKey(fx0, fx1, fz0, fz1, pl.at[1]));
        }
        return key;
      };
      // Other lights and lamps: soft shadows (as game3d.rs's finish_frame).
      // Kept from frame to frame while what they depend on is the same (a
      // still scene, the camera moving round it): the blockers, the lights
      // and the planes.
      const visKey = blockers.length ? shadowKey(blockers, planes) : 0;
      const vis = visKey && visKey === visKept.key && visKept.vis.length === planes.length ? visKept.vis : planes.map((pl) => {
        if (!blockers.length) return null;
        const g = shadowGrid(pl.g), w = pl.half[0] * 2, d = pl.half[1] * 2, left = pl.at[0] - pl.half[0], near = pl.at[2] + pl.half[1], h = pl.at[1] + LIFT / 2;
        // A light's direction goes on and on; the way to a lamp stops at it.
        // A light that casts no shadows reaches everywhere.
        const ways = [...scene.lights.map(([l, , , , quiet]) => (quiet ? null : () => [l, Infinity])), ...scene.lamps.map(([p, , , , quiet]) => (quiet ? null : (at) => [sub3(p, at), 1]))];
        const seen = new Float32Array(ways.length * (g + 1) * (g + 1));
        let n = 0;
        for (const way of ways) for (let i = 0; i <= g; i++) for (let j = 0; j <= g; j++) {
          if (!way) {
            seen[n++] = 1;
            continue;
          }
          const at = [left + (w * i) / g, h, near - (d * j) / g];
          const [to, upto] = way(at);
          seen[n++] = blocked(at, to, upto, blockers) ? 0 : 1;
        }
        return { left, near, w, d, g, seen };
      });
      visKept.key = visKey;
      visKept.vis = vis;
      // The parts of each plane that a higher plane covers (a floor on the
      // ground): its shadows aren't drawn there, or they'd paint over it.
      const rectOf = (pl) => [pl.at[0] - pl.half[0], pl.at[0] + pl.half[0], pl.at[2] - pl.half[1], pl.at[2] + pl.half[1]];
      const covers = planes.map((pl) => planes.filter((q) => q.at[1] > pl.at[1] + 1e-4).map(rectOf));
      const coveredBy = (k, x0, x1, z0, z1) => covers[k].some(([a, b, c, d]) => a <= x0 + 1e-9 && b >= x1 - 1e-9 && c <= z0 + 1e-9 && d >= z1 - 1e-9);
      planes.forEach((pl, k) => {
        const v = vis[k];
        if (!v) return;
        // Drawn in the plane's own pieces (a lamp's are finer than the grid
        // the shadows are worked out in), so the lamp's light matches.
        const g = pl.g, h = pl.at[1] + LIFT / 2, others = scene.lights.length + scene.lamps.length;
        const point = (i, j) => { const x = v.left + (v.w * i) / g, z = v.near - (v.d * j) / g; return [[x, h, z], [((x - v.left) / v.w) * pl.rk[0], (1 - (v.near - z) / v.d) * pl.rk[1]]]; };
        const dark = (i, j) => { const at = point(i, j)[0]; for (let k = 0; k < others; k++) if (visAt(v, at, k) < 1) return true; return false; };
        for (let i = 0; i < g; i++) for (let j = 0; j < g; j++) {
          if (!(dark(i, j) || dark(i + 1, j) || dark(i + 1, j + 1) || dark(i, j + 1))) continue;
          if (coveredBy(k, v.left + (v.w * i) / g, v.left + (v.w * (i + 1)) / g, v.near - (v.d * (j + 1)) / g, v.near - (v.d * j) / g)) continue;
          const [p00, p10, p11, p01] = [point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1)];
          const tris = [{ p: [p00[0], p10[0], p11[0]], uv: [p00[1], p10[1], p11[1]] }, { p: [p00[0], p11[0], p01[0]], uv: [p00[1], p11[1], p01[1]] }];
          const key = pieceKey(v.left + (v.w * i) / g, v.left + (v.w * (i + 1)) / g, v.near - (v.d * (j + 1)) / g, v.near - (v.d * j) / g, pl.at[1]) - 1e-7;
          emit(tris, pl.c, null, null, { ground: { main: true, vis: v }, key });
        }
      });
      if (light[1] < 0.05) return;
      // Each caster's shadow on a height, worked out once a frame for each
      // height the planes are at (many small planes often share one).
      const byHeight = new Map();
      const footprints = (h) => {
        let all = byHeight.get(h);
        if (all) return all;
        all = [];
        for (const t of casters) {
          let above = false;
          for (const p of t) if (p[1] > h + 1e-4) { above = true; break; }
          if (!above) continue;
          let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity;
          const pts = t.map((p) => {
            const s = Math.max(0, (p[1] - h) / light[1]), x = p[0] - light[0] * s, z = p[2] - light[2] * s;
            if (x < x0) x0 = x;
            if (x > x1) x1 = x;
            if (z < z0) z0 = z;
            if (z > z1) z1 = z;
            return [x, z];
          });
          all.push([pts, [x0, x1, z0, z1]]);
        }
        byHeight.set(h, all);
        return all;
      };
      planes.forEach((pl, k) => {
        const h = pl.at[1], w = pl.half[0] * 2, d = pl.half[1] * 2, left = pl.at[0] - pl.half[0], near = pl.at[2] + pl.half[1];
        // Only the shadows that fall on this plane's rectangle.
        const px0 = left, px1 = left + w, pz0 = near - d, pz1 = near;
        const flat = footprints(h).filter(([, b]) => !(b[1] < px0 || b[0] > px1 || b[3] < pz0 || b[2] > pz1));
        if (!flat.length) return;
        const g = shadowGrid(pl.g);
        // Each shadow goes to the cells its bounds reach, in the casters'
        // order, so a cell looks only at the shadows that can fall on it.
        const cells = new Array(g * g);
        const cell = (v, lo, size) => Math.min(g - 1, Math.max(0, Math.floor(((v - lo) / size) * g)));
        for (const f of flat) {
          const b = f[1], i0 = cell(b[0], left, w), i1 = cell(b[1], left, w), j0 = cell(near - b[3], 0, d), j1 = cell(near - b[2], 0, d);
          for (let i = i0; i <= i1; i++) for (let j = j0; j <= j1; j++) (cells[i * g + j] ||= []).push(f);
        }
        for (let i = 0; i < g; i++) for (let j = 0; j < g; j++) {
          const here = cells[i * g + j];
          if (!here) continue;
          const x0 = left + (w * i) / g, x1 = left + (w * (i + 1)) / g, z1 = near - (d * j) / g, z0 = near - (d * (j + 1)) / g;
          const tris = [];
          // The higher planes in this cell. A shadow is cut only by the ones
          // it reaches (one small plane on the ground would otherwise split
          // the whole cell into pieces that every shadow is tried against).
          const cuts = covers[k].filter(([a, b, c, d]) => !(a >= x1 || b <= x0 || c >= z1 || d <= z0));
          const whole = [[x0, x1, z0, z1]];
          for (const [pts, b] of here) for (const [fx0, fx1, fz0, fz1] of (cuts.length ? cutsFor(b, cuts, x0, x1, z0, z1, whole) : whole)) {
            if (b[1] < fx0 || b[0] > fx1 || b[3] < fz0 || b[2] > fz1) continue;
            const poly = clipRect(pts, fx0, fx1, fz0, fz1);
            // One that only touches the piece's edge leaves nothing to draw.
            let area = 0;
            for (let i = 0; i < poly.length; i++) area += poly[i][0] * poly[(i + 1) % poly.length][1] - poly[(i + 1) % poly.length][0] * poly[i][1];
            if (Math.abs(area) < 1e-9) continue;
            const at = (q) => [[q[0], h + LIFT, q[1]], [((q[0] - left) / w) * pl.rk[0], (1 - (near - q[1]) / d) * pl.rk[1]]];
            for (let k = 1; k + 1 < poly.length; k++) {
              const a = at(poly[0]), b2 = at(poly[k]), c = at(poly[k + 1]);
              tris.push({ p: [a[0], b2[0], c[0]], uv: [a[1], b2[1], c[1]] });
            }
          }
          if (!tris.length) continue;
          // Just after the piece of the plane it lies on (and its soft shadow).
          const key = cellKey(pl, x0, x1, z0, z1) - 2e-7;
          emit(tris, pl.c, null, null, { ground: { main: false, vis: vis[k] }, key });
        }
      });
    }
    function flush3() {
      shadows3();
      const flats = scene.flats;
      scene.flats = [];
      if (!ctx || !tris3.length) return;
      // A plane's pieces under a higher plane, seen from above it, are hidden:
      // leave them out (drawn far to near, a big piece of the ground could
      // sort after the smaller pieces of a floor on it and paint over them).
      if (flats.length > 1) {
        const ey = scene.eye[1];
        tris3 = tris3.filter((t) => !t.flat || !flats.some(([y, x0, x1, z0, z1]) =>
          y > t.flat[0] + 1e-4 && ey > y && x0 <= t.flat[1] + 1e-9 && x1 >= t.flat[2] - 1e-9 && z0 <= t.flat[3] + 1e-9 && z1 >= t.flat[4] - 1e-9));
      }
      raster(tris3);
      tris3 = [];
      // Each frame starts where nothing is moved.
      xf = SAME3; xfKept = [];
    }
    // The 3D drawing, a pixel at a time with a depth buffer (each pixel shows
    // the nearest face there, whatever the faces' sizes): solid faces first,
    // then the shadows lying on them, then see-through faces far to near. The
    // pixels go on the canvas as one picture, over what's drawn before.
    let zbuf = null, pix = null, frame3 = null, layer3 = null;
    const texels = new WeakMap();
    function texelsOf(img) {
      if (texels.has(img)) return texels.get(img);
      let t = null;
      try {
        const w = img.naturalWidth, h = img.naturalHeight, c = document.createElement("canvas");
        c.width = w; c.height = h;
        const x = c.getContext("2d");
        x.drawImage(img, 0, 0);
        t = { w, h, data: new Uint32Array(x.getImageData(0, 0, w, h).data.buffer) };
      } catch {}
      texels.set(img, t);
      return t;
    }
    // Screen pixels per game pixel the 3D is drawn at: the screen's own,
    // or game pixels while frames take too long (then scaled up smoothly).
    let fine = true;
    // On the GPU when the browser has WebGL2: the same three passes as the
    // pixel-by-pixel drawing below (solid faces with a depth buffer, shadows
    // just over them, see-through faces far to near), drawn into a canvas of
    // its own that goes over the 2D canvas as one picture. Depth is 1/w, as
    // in the depth buffer below, so the same faces win.
    let gl3 = null;
    function glRaster() {
      if (gl3 === false) return null;
      if (gl3) return gl3.lost ? null : gl3;
      try {
        if (typeof document === "undefined") { gl3 = false; return null; }
        const canvas = document.createElement("canvas");
        const gl = canvas.getContext("webgl2", { premultipliedAlpha: true, antialias: false, alpha: true, depth: true, stencil: false, preserveDrawingBuffer: false });
        if (!gl) { gl3 = false; return null; }
        const shader = (type, src) => {
          const sh = gl.createShader(type);
          gl.shaderSource(sh, src);
          gl.compileShader(sh);
          if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
          return sh;
        };
        const prog = gl.createProgram();
        gl.attachShader(prog, shader(gl.VERTEX_SHADER, `#version 300 es
          in vec4 at; in vec4 colour; in vec3 uvt;
          out vec4 c; out vec3 t;
          void main() { gl_Position = at; c = colour; t = uvt; }`));
        gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, `#version 300 es
          precision highp float;
          in vec4 c; in vec3 t;
          uniform sampler2D pic;
          out vec4 o;
          void main() {
            vec4 p = c;
            if (t.z > 0.5) {
              vec4 x = texture(pic, t.xy);
              if (t.z > 1.5) { if (x.a < 0.5) discard; x.a = 1.0; }
              if (x.a < 8.0 / 255.0) discard;
              p = vec4(x.rgb * c.rgb, x.a * c.a);
            }
            o = vec4(p.rgb * p.a, p.a);
          }`));
        gl.linkProgram(prog);
        if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog));
        const buf = gl.createBuffer();
        const loc = { at: gl.getAttribLocation(prog, "at"), colour: gl.getAttribLocation(prog, "colour"), uvt: gl.getAttribLocation(prog, "uvt"), pic: gl.getUniformLocation(prog, "pic") };
        // A picture not loaded yet (or from another site) is grey, as below.
        const grey = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, grey);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([204, 204, 204, 255]));
        gl3 = { canvas, gl, prog, buf, loc, grey, textures: new WeakMap(), lost: false };
        canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); gl3.lost = true; });
        return gl3;
      } catch (e) {
        gl3 = false;
        return null;
      }
    }
    function glTexture(g, img) {
      const gl = g.gl;
      if (!img.complete || !img.naturalWidth) return g.grey;
      let t = g.textures.get(img);
      if (t) return t;
      t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      try {
        gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
      } catch {
        g.textures.set(img, g.grey);
        return g.grey;
      }
      // Each screen pixel takes the picture's nearest pixel, as below.
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      // A material's picture repeats (WebGL 2 repeats any size of picture).
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
      g.textures.set(img, t);
      return t;
    }
    function rasterGL(list, solid, over, clear) {
      const g = glRaster();
      if (!g) return false;
      const gl = g.gl, canvas = ctx.canvas;
      if (g.canvas.width !== canvas.width || g.canvas.height !== canvas.height) {
        g.canvas.width = canvas.width;
        g.canvas.height = canvas.height;
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clearDepth(1);
      // Clearing leaves the depth buffer alone while writing to it is off
      // (as the last pass leaves it).
      gl.depthMask(true);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.useProgram(g.prog);
      gl.enable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.bindBuffer(gl.ARRAY_BUFFER, g.buf);
      const STRIDE = 11 * 4;
      gl.enableVertexAttribArray(g.loc.at);
      gl.vertexAttribPointer(g.loc.at, 4, gl.FLOAT, false, STRIDE, 0);
      gl.enableVertexAttribArray(g.loc.colour);
      gl.vertexAttribPointer(g.loc.colour, 4, gl.FLOAT, false, STRIDE, 16);
      gl.enableVertexAttribArray(g.loc.uvt);
      gl.vertexAttribPointer(g.loc.uvt, 3, gl.FLOAT, false, STRIDE, 32);
      gl.activeTexture(gl.TEXTURE0);
      gl.uniform1i(g.loc.pic, 0);
      // Each pass: its triangles in order, in runs that share a picture.
      const pass = (tris, lift, writeDepth, depthFunc) => {
        if (!tris.length) return;
        gl.depthMask(writeDepth);
        gl.depthFunc(depthFunc);
        const data = new Float32Array(tris.length * 33);
        let n = 0, start = 0, runPic = undefined;
        const runs = [];
        tris.forEach((t, i) => {
          const pic = t.img || null;
          if (pic !== runPic) { if (i > start) runs.push([start, i, runPic]); start = i; runPic = pic; }
          let cr, cg, cb, ca;
          if (t.img) { const m = t.tint ? t.tint : [1 - t.shade, 1 - t.shade, 1 - t.shade]; cr = m[0]; cg = m[1]; cb = m[2]; ca = t.soft ?? 1; }
          else { cr = t.rgba[0] / 255; cg = t.rgba[1] / 255; cb = t.rgba[2] / 255; ca = t.rgba[3] / 255; }
          for (let k = 0; k < 3; k++) {
            // Back from the screen to clip space: x and y times w, and a
            // depth that falls evenly with 1/w (1/w of 10 is the near cut).
            // Shadows lie a centimetre over their plane: they pass there
            // (each corner nearer by 0.02 of its 1/w squared, as below).
            const w = 1 / t.iw[k], p = t.pts[k], z = lift ? t.iw[k] + 0.02 * t.iw[k] * t.iw[k] : t.iw[k];
            data[n++] = ((p[0] / W) * 2 - 1) * w;
            data[n++] = (1 - (p[1] / H) * 2) * w;
            data[n++] = (1 - 0.2 * z) * w;
            data[n++] = w;
            data[n++] = cr; data[n++] = cg; data[n++] = cb; data[n++] = ca;
            const uv = t.uv && t.uv[k];
            data[n++] = uv ? uv[0] : 0; data[n++] = uv ? uv[1] : 0; data[n++] = t.img ? (t.cut ? 2 : 1) : 0;
          }
        });
        runs.push([start, tris.length, runPic]);
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STREAM_DRAW);
        for (const [a, b, pic] of runs) {
          gl.bindTexture(gl.TEXTURE_2D, pic ? glTexture(g, pic) : g.grey);
          gl.drawArrays(gl.TRIANGLES, a * 3, (b - a) * 3);
        }
      };
      // Solid faces in any order (grouped by picture); the rest far to near.
      const byPic = solid.slice().sort((p, q) => (p.img ? 1 : 0) - (q.img ? 1 : 0));
      pass(byPic, 0, true, gl.LESS);
      pass(over, 1, false, gl.LEQUAL);
      pass(clear, 0, false, gl.LESS);
      if (gl.isContextLost()) return false;
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      clip3(canvas);
      ctx.drawImage(g.canvas, 0, 0, canvas.width, canvas.height);
      ctx.restore();
      return true;
    }
    function raster(list) {
      const started = performance.now();
      const canvas = ctx.canvas, ratio = W > 0 ? canvas.width / W : 1, k = fine ? ratio : Math.min(ratio, 1);
      const DW = Math.max(1, Math.round(W * k)), DH = Math.max(1, Math.round(H * k));
      if (!frame3 || frame3.width !== DW || frame3.height !== DH) {
        frame3 = new ImageData(DW, DH);
        pix = new Uint32Array(frame3.data.buffer);
        zbuf = new Float32Array(DW * DH);
        layer3 = document.createElement("canvas");
        layer3.width = DW; layer3.height = DH;
      }
      let x0 = DW, y0 = DH, x1 = -1, y1 = -1;
      const solid = [], over = [], clear = [];
      for (const t of list) {
        if (t.over) over.push(t);
        else if (t.soft != null || (!t.img && t.rgba[3] < 255)) clear.push(t);
        else solid.push(t);
      }
      over.sort((p, q) => q.depth - p.depth);
      clear.sort((p, q) => q.depth - p.depth);
      if (rasterGL(list, solid, over, clear)) return;
      // The pixels touched last time are cleared (not the whole buffer).
      if (raster.box) {
        const [bx0, by0, bx1, by1] = raster.box;
        for (let y = by0; y <= by1 && y < DH; y++) { pix.fill(0, y * DW + bx0, y * DW + Math.min(bx1, DW - 1) + 1); zbuf.fill(0, y * DW + bx0, y * DW + Math.min(bx1, DW - 1) + 1); }
      }
      const draw = (t, mode) => {
        const [a, b, c] = t.pts, ax = a[0] * k, ay = a[1] * k, bx = b[0] * k, by = b[1] * k, cx = c[0] * k, cy = c[1] * k;
        const area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
        if (Math.abs(area) < 1e-9) return;
        const ly = Math.max(0, Math.floor(Math.min(ay, by, cy))), hy = Math.min(DH - 1, Math.ceil(Math.max(ay, by, cy)));
        const lxAll = Math.max(0, Math.floor(Math.min(ax, bx, cx))), hxAll = Math.min(DW - 1, Math.ceil(Math.max(ax, bx, cx)));
        if (lxAll > hxAll || ly > hy) return;
        const inv = 1 / area;
        // Each corner's share at a pixel's middle (px, py) is A·px + B·py + C.
        const A0 = (by - cy) * inv, B0 = (cx - bx) * inv, C0 = (bx * cy - cx * by) * inv;
        const A1 = (cy - ay) * inv, B1 = (ax - cx) * inv, C1 = (cx * ay - ax * cy) * inv;
        const A2 = -A0 - A1, B2 = -B0 - B1, C2 = 1 - C0 - C1;
        const [w0, w1, w2] = t.iw;
        const Az = A0 * w0 + A1 * w1 + A2 * w2;
        const tex = t.img ? texelsOf(t.img) : null;
        let r = 204, g = 204, bl = 204, al = 255;
        if (!t.img) [r, g, bl, al] = t.rgba;
        const solidColor = !t.img && al === 255 ? (((255 << 24) | (bl << 16) | (g << 8) | r) >>> 0) : 0;
        const mul = t.img ? (t.tint ? t.tint : [1 - t.shade, 1 - t.shade, 1 - t.shade]) : null;
        const uv = t.uv;
        // Picture places over 1/w, which change evenly across the screen.
        let U0 = 0, U1 = 0, U2 = 0, V0 = 0, V1 = 0, V2 = 0;
        if (tex) { U0 = uv[0][0] * w0; U1 = uv[1][0] * w1; U2 = uv[2][0] * w2; V0 = uv[0][1] * w0; V1 = uv[1][1] * w1; V2 = uv[2][1] * w2; }
        let touched = false;
        for (let y = ly; y <= hy; y++) {
          const py = y + 0.5;
          // Where along this row all three shares are at least 0.
          let lo = lxAll, hi = hxAll, empty = false;
          for (const [A, B, C] of [[A0, B0, C0], [A1, B1, C1], [A2, B2, C2]]) {
            const e = B * py + C;
            if (Math.abs(A) < 1e-12) { if (e < -1e-9) { empty = true; break; } continue; }
            const at = -e / A - 0.5;
            if (A > 0) { const v = Math.ceil(at - 1e-9); if (v > lo) lo = v; }
            else { const v = Math.floor(at + 1e-9); if (v < hi) hi = v; }
          }
          if (empty || lo > hi) continue;
          touched = true;
          if (lo < x0) x0 = lo; if (hi > x1) x1 = hi; if (y < y0) y0 = y; if (y > y1) y1 = y;
          const px = lo + 0.5;
          let e0 = A0 * px + B0 * py + C0, e1 = A1 * px + B1 * py + C1;
          let z = e0 * w0 + e1 * w1 + (1 - e0 - e1) * w2;
          let i = y * DW + lo;
          if (solidColor && mode === 0) {
            // A solid colour: only the depth test per pixel.
            for (let x = lo; x <= hi; x++, i++, z += Az) {
              if (z > zbuf[i]) { zbuf[i] = z; pix[i] = solidColor; }
            }
            continue;
          }
          for (let x = lo; x <= hi; x++, i++, z += Az, e0 += A0, e1 += A1) {
            const zb = zbuf[i];
            // Shadows lie a centimetre over their plane: they pass there.
            if (mode === 1 ? z < zb - 0.02 * z * z : z <= zb) continue;
            let pr = r, pg = g, pb = bl, pa = al;
            if (t.img) {
              if (tex) {
                const e2 = 1 - e0 - e1;
                const u = (e0 * U0 + e1 * U1 + e2 * U2) / z, v = (e0 * V0 + e1 * V1 + e2 * V2) / z;
                // Past the picture's edge it repeats.
                const fu = u - Math.floor(u), fv = v - Math.floor(v);
                const tx = Math.min(tex.w - 1, Math.floor((u >= 1 && fu < 1e-6 ? 1 : fu) * tex.w)), ty = Math.min(tex.h - 1, Math.floor((v >= 1 && fv < 1e-6 ? 1 : fv) * tex.h));
                const c4 = tex.data[ty * tex.w + tx];
                pa = c4 >>> 24;
                if (t.cut) { if (pa < 128) continue; pa = 255; }
                if (pa < 8) continue;
                if (t.soft != null) pa *= t.soft;
                pr = c4 & 255; pg = (c4 >>> 8) & 255; pb = (c4 >>> 16) & 255;
              }
              pr *= mul[0]; pg *= mul[1]; pb *= mul[2];
            }
            if (pa < 255) {
              // Over what's there (a see-through face, or a picture's soft edge).
              const was = pix[i], f = pa / 255, wa = (was >>> 24) / 255, oa = f + wa * (1 - f);
              if (oa <= 0) continue;
              pr = (pr * f + (was & 255) * wa * (1 - f)) / oa;
              pg = (pg * f + ((was >>> 8) & 255) * wa * (1 - f)) / oa;
              pb = (pb * f + ((was >>> 16) & 255) * wa * (1 - f)) / oa;
              pa = oa * 255;
            } else if (mode === 0) zbuf[i] = z;
            pix[i] = ((pa & 255) << 24 | (pb & 255) << 16 | (pg & 255) << 8 | (pr & 255)) >>> 0;
          }
        }
        return touched;
      };
      for (const t of solid) draw(t, 0);
      for (const t of over) draw(t, 1);
      for (const t of clear) draw(t, 2);
      raster.box = x1 >= x0 ? [x0, y0, x1, y1] : null;
      if (x1 >= x0) {
        const lc = layer3.getContext("2d");
        lc.clearRect(0, 0, DW, DH);
        lc.putImageData(frame3, 0, 0, x0, y0, x1 - x0 + 1, y1 - y0 + 1);
        ctx.save();
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        clip3(canvas);
        ctx.imageSmoothingEnabled = DW !== canvas.width;
        ctx.drawImage(layer3, 0, 0, canvas.width, canvas.height);
        ctx.restore();
      }
      // Too slow at the screen's pixels: game pixels from the next frame;
      // quick again at game pixels: back to the screen's.
      const took = performance.now() - started;
      if (fine && took > 12 && ratio > 1) { fine = false; raster.box = null; }
      else if (!fine && took * ratio * ratio < 8) { fine = true; raster.box = null; }
    }
    // A four-cornered face (a, b along the bottom, then c, d along the top),
    // cut into g by g pieces; the picture's top is along d to c.
    // A picture that repeats every `repeat` metres goes across it that many times.
    function quad(a, b, c, d, g, out, repeat) {
      const at = (u, v) => [0, 1, 2].map((k) => a[k] * (1 - u) * (1 - v) + b[k] * u * (1 - v) + c[k] * u * v + d[k] * (1 - u) * v);
      const su = times(Math.hypot(...sub3(b, a)), repeat || 0), sv = times(Math.hypot(...sub3(d, a)), repeat || 0);
      for (let i = 0; i < g; i++) for (let j = 0; j < g; j++) {
        const u0 = i / g, u1 = (i + 1) / g, v0 = j / g, v1 = (j + 1) / g;
        const p00 = at(u0, v0), p10 = at(u1, v0), p11 = at(u1, v1), p01 = at(u0, v1);
        const t00 = [u0 * su, (1 - v0) * sv], t10 = [u1 * su, (1 - v0) * sv], t11 = [u1 * su, (1 - v1) * sv], t01 = [u0 * su, (1 - v1) * sv];
        out.push({ p: [p00, p10, p11], uv: [t00, t10, t11] }, { p: [p00, p11, p01], uv: [t00, t11, t01] });
      }
      return out;
    }
    // How many pieces a textured face is cut into, each way (as natively).
    // A lamp's pool of light needs a plane in small pieces to show.
    // (And soft shadows from other lights: 8 pieces a side.)
    // A lamp's pool needs pieces of about a quarter of its reach, so a face
    // is cut by its size: a small box stays whole, a big floor gets up to 16
    // (cutting every face into 16 made a room of boxes far too slow).
    // A shape no lamp reaches (`at`: its middle) stays whole.
    const lampPieces = (size, at) => {
      const near = scene.lamps.filter(([p, reach]) => !at || Math.hypot(p[0] - at[0], p[1] - at[1], p[2] - at[2]) < reach + size);
      if (!near.length) return 1;
      // A spot's pool is as wide as its cone where it lands: pieces of about
      // half of that show its edge.
      const piece = (l) => {
        if (!l[3] || !at) return l[1] / 4;
        const half = Math.acos(Math.max(-1, Math.min(1, l[3][3])));
        return Math.min(l[1] / 4, (Math.hypot(l[0][0] - at[0], l[0][1] - at[1], l[0][2] - at[2]) * Math.tan(Math.min(half, 1.4))) / 2);
      };
      const step = Math.min(...near.map(piece));
      return Math.min(16, Math.max(1, Math.ceil(size / Math.max(0.05, step))));
    };
    // `size`: how big the face (or the box) is across. Planes take soft
    // shadows in 8 pieces a side.
    // A plane under fog is cut into pieces about a third of the fog's band
    // across (at most 8), so the fog thickens smoothly over it without
    // drawing many more triangles than it needs.
    const fogPieces = (size) => (scene.fog ? Math.min(8, Math.max(1, Math.ceil(size / ((scene.fog[2] - scene.fog[1]) / 3)))) : 1);
    const grid = (c, size, plane, at) => Math.max(lampPieces(size, at), plane && scene.shadows && scene.lights.length ? 8 : 1, plane ? fogPieces(size) : 1, isPicture(c) || (matOf(c) && matOf(c).picture) ? 4 : 1);
    const repeatOf = (c) => (matOf(c) ? matOf(c).repeat : 0);
    // The camera's right and its up, in the world.
    const viewWays = () => {
      const f = norm3(sub3(scene.look, scene.eye));
      const right = norm3(cross3(f, Math.abs(f[0]) < 1e-4 && Math.abs(f[2]) < 1e-4 ? [0, 0, -1] : [0, 1, 0]));
      return [right, cross3(right, f)];
    };
    // What game.card and game.puff are given: the picture, its part, where,
    // how tall and the colour over it; null while the picture loads.
    const cutOut = (a) => {
      const img = ctx ? picture(String(a[0])) : null;
      if (!img) return null;
      const iw = img.naturalWidth, ih = img.naturalHeight;
      let [sx, sy, sw, sh] = [1, 2, 3, 4].map((i) => num(a[i], 0));
      if (!sw || !sh) [sx, sy, sw, sh] = [0, 0, iw, ih];
      const tall = num(a[8], 1) * Math.hypot(xf[1], xf[5], xf[9]), wide = tall * Math.abs(sw / sh);
      if (!(tall > 0)) return null;
      const at = at3([num(a[5], 0), num(a[6], 0), num(a[7], 0)]);
      const u0 = sx / iw, v0 = sy / ih, u1 = (sx + sw) / iw, v1 = (sy + sh) / ih;
      // Its two triangles: from `low` to `high` of its height, along `up`.
      const quad = (across, up, low, high) => {
        const p = (x, y) => at.map((v, i) => v + across[i] * x * wide + up[i] * y * tall), n = [[0, 1, 0], [0, 1, 0], [0, 1, 0]];
        const [A, B, C, D] = [p(-0.5, low), p(0.5, low), p(0.5, high), p(-0.5, high)];
        return [{ p: [A, B, C], uv: [[u0, v1], [u1, v1], [u1, v0]], n }, { p: [A, C, D], uv: [[u0, v1], [u1, v0], [u0, v0]], n }];
      };
      return { img, at, quad, over: a[9] == null ? [255, 255, 255, 255] : rgb(a[9]) };
    };
    function boxTris(at, size, spin, g, repeat) {
      const [hx, hy, hz] = size.map((v) => v / 2), sn = Math.sin(spin), cs = Math.cos(spin);
      const p = (x, y, z) => [at[0] + x * cs + z * sn, at[1] + y, at[2] - x * sn + z * cs];
      const c = [p(-hx, -hy, -hz), p(hx, -hy, -hz), p(hx, hy, -hz), p(-hx, hy, -hz), p(-hx, -hy, hz), p(hx, -hy, hz), p(hx, hy, hz), p(-hx, hy, hz)];
      const out = [];
      for (const f of [[4, 5, 6, 7], [1, 0, 3, 2], [5, 1, 2, 6], [0, 4, 7, 3], [7, 6, 2, 3], [0, 1, 5, 4]]) quad(c[f[0]], c[f[1]], c[f[2]], c[f[3]], g, out, repeat);
      return out;
    }
    function sphereTris(at, r) {
      const rings = 12, segs = 24, out = [];
      const p = (i, j) => { const th = (i / rings) * Math.PI, ph = (j / segs) * Math.PI * 2; return [at[0] + r * Math.sin(th) * Math.cos(ph), at[1] + r * Math.cos(th), at[2] + r * Math.sin(th) * Math.sin(ph)]; };
      const uv = (i, j) => [1 - j / segs, i / rings];
      for (let i = 0; i < rings; i++) for (let j = 0; j < segs; j++) {
        const a = p(i, j), b = p(i + 1, j), c = p(i + 1, j + 1), d = p(i, j + 1);
        // On a sphere the surface faces straight out from the middle.
        const out_ = (q) => norm3(sub3(q, at));
        if (i > 0) out.push({ p: [a, b, d], uv: [uv(i, j), uv(i + 1, j), uv(i, j + 1)], n: [a, b, d].map(out_) });
        if (i < rings - 1) out.push({ p: [b, c, d], uv: [uv(i + 1, j), uv(i + 1, j + 1), uv(i, j + 1)], n: [b, c, d].map(out_) });
      }
      return out;
    }
    function parseObj(text) {
      const vs = [], ts = [], ns = [], out = [];
      const index = (x, len) => { const i = parseInt(x, 10); if (isNaN(i)) return -1; const k = i < 0 ? len + i : i - 1; return k >= 0 && k < len ? k : -1; };
      for (const line of String(text).split("\n")) {
        const w = line.trim().split(/\s+/);
        if (w[0] === "v" && w.length >= 4) vs.push([+w[1] || 0, +w[2] || 0, +w[3] || 0]);
        else if (w[0] === "vt") ts.push([+w[1] || 0, 1 - (+w[2] || 0)]);
        else if (w[0] === "vn" && w.length >= 4) ns.push(norm3([+w[1] || 0, +w[2] || 0, +w[3] || 0]));
        else if (w[0] === "f") {
          const corners = [];
          for (const x of w.slice(1)) {
            const parts = x.split("/"), v = index(parts[0], vs.length);
            if (v < 0) continue;
            const t = parts.length > 1 ? index(parts[1], ts.length) : -1;
            const nn = parts.length > 2 ? index(parts[2], ns.length) : -1;
            corners.push([vs[v], t >= 0 ? ts[t] : [0, 0], nn >= 0 ? ns[nn] : null]);
          }
          for (let k = 1; k + 1 < corners.length; k++) {
            const c3 = [corners[0], corners[k], corners[k + 1]];
            out.push({ p: c3.map((c) => c[0]), uv: c3.map((c) => c[1]), n: c3.every((c) => c[2]) ? c3.map((c) => c[2]) : null });
          }
        }
      }
      return out;
    }
    // glTF (.gltf, .glb): the same reading as damn-rt/src/gltf.rs.
    function loadGltf(name, bytes, beside) {
      const u8 = new Uint8Array(bytes);
      let json, glbBin = null;
      if (u8[0] === 0x67 && u8[1] === 0x6c && u8[2] === 0x54 && u8[3] === 0x46) {
        const dv = new DataView(bytes);
        for (let at = 12; at + 8 <= u8.length;) {
          const len = dv.getUint32(at, true), kind = dv.getUint32(at + 4, true), body = u8.subarray(at + 8, at + 8 + len);
          if (kind === 0x4e4f534a) json = new TextDecoder().decode(body);
          else if (kind === 0x004e4942) glbBin = body;
          at += 8 + len;
        }
      } else json = new TextDecoder().decode(u8);
      const doc = JSON.parse(json);
      const dir = name.includes("/") ? name.slice(0, name.lastIndexOf("/") + 1) : "";
      const dataUri = (u) => Uint8Array.from(atob(u.slice(u.indexOf(";base64,") + 8)), (ch) => ch.charCodeAt(0));
      const buffers = (doc.buffers || []).map((b, i) => (b.uri == null ? (i === 0 ? glbBin : null) : b.uri.startsWith("data:") ? dataUri(b.uri) : beside(dir + decodeURIComponent(b.uri))));
      const views = doc.bufferViews || [], accs = doc.accessors || [];
      const viewBytes = (vi) => { const v = views[vi], buf = v && buffers[v.buffer]; return buf ? [buf.subarray(v.byteOffset || 0, (v.byteOffset || 0) + v.byteLength), v.byteStride || 0] : null; };
      const read = (ai) => {
        const a = accs[ai]; if (!a) return null;
        const width = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 }[a.type], size = { 5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4 }[a.componentType];
        const vb = viewBytes(a.bufferView); if (!width || !size || !vb) return null;
        const [b, st] = vb, stride = st || size * width, dv = new DataView(b.buffer, b.byteOffset, b.byteLength), out = [];
        for (let e = 0; e < a.count; e++) for (let k = 0; k < width; k++) {
          const i = (a.byteOffset || 0) + e * stride + k * size, t = a.componentType, nz = a.normalized;
          out.push(t === 5126 ? dv.getFloat32(i, true) : t === 5125 ? dv.getUint32(i, true) : t === 5123 ? (nz ? dv.getUint16(i, true) / 65535 : dv.getUint16(i, true)) : t === 5122 ? (nz ? Math.max(-1, dv.getInt16(i, true) / 32767) : dv.getInt16(i, true)) : t === 5121 ? (nz ? dv.getUint8(i) / 255 : dv.getUint8(i)) : (nz ? Math.max(-1, dv.getInt8(i) / 127) : dv.getInt8(i)));
        }
        return [out, width];
      };
      const mul = (a, b) => a.map((row) => [0, 1, 2, 3].map((c) => row.reduce((sum, x, k) => sum + x * b[k][c], 0)));
      const ident = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]];
      const picture = (ti) => {
        const t = (doc.textures || [])[ti], ii = t && t.source, img = (doc.images || [])[ii];
        if (!img) return null;
        if (img.uri && !img.uri.startsWith("data:")) return { file: dir + decodeURIComponent(img.uri) };
        const data = img.uri ? dataUri(img.uri) : (viewBytes(img.bufferView) || [null])[0];
        return data ? { key: `${name}#image${ii}`, data, mime: img.mimeType || "image/png" } : null;
      };
      // The model as read (game3d.rs's Model): nodes, meshes, skins and
      // animations, posed by poseGltf.
      const nodes = (doc.nodes || []).map((n) => ({
        matrix: n.matrix && n.matrix.length === 16 ? [0, 1, 2, 3].map((r) => [n.matrix[r], n.matrix[4 + r], n.matrix[8 + r], n.matrix[12 + r]]) : null,
        t: n.translation || [0, 0, 0], r: n.rotation || [0, 0, 0, 1], s: n.scale || [1, 1, 1],
        children: n.children || [], mesh: n.mesh, skin: n.skin, weights: n.weights && n.weights.length ? n.weights : null,
      }));
      const scene = (doc.scenes || [])[doc.scene || 0];
      const kids = new Set(nodes.flatMap((n) => n.children));
      const roots = scene ? scene.nodes || [] : nodes.map((_, i) => i).filter((i) => !kids.has(i));
      // An attribute of a primitive (or of a morph target, whose attributes are its own fields).
      const attr = (prim, k, w, len) => { const at = prim.attributes || prim; if (at[k] == null) return null; const r = read(at[k]); return r && r[1] === w && (len == null || r[0].length === len) ? r[0] : null; };
      const meshes = (doc.meshes || []).map((mesh) => (mesh.primitives || []).flatMap((prim) => {
        if ((prim.mode ?? 4) !== 4) return [];
        const pos = read(prim.attributes.POSITION); if (!pos || pos[1] !== 3) return [];
        const corners = pos[0].length / 3, ix = prim.indices != null ? read(prim.indices) : null;
        const pbr = ((doc.materials || [])[prim.material] || {}).pbrMetallicRoughness || {};
        const f = pbr.baseColorFactor || [1, 1, 1, 1];
        return [{
          pos: pos[0], uv: attr(prim, "TEXCOORD_0", 2), nrm: attr(prim, "NORMAL", 3, pos[0].length),
          joints: attr(prim, "JOINTS_0", 4, corners * 4), weights: attr(prim, "WEIGHTS_0", 4, corners * 4),
          order: ix && ix[1] === 1 ? ix[0] : [...Array(corners).keys()],
          rgba: f.map((x) => Math.round(x * 255)), picture: pbr.baseColorTexture ? picture(pbr.baseColorTexture.index) : null,
          // Morph targets: how far each corner moves (and its direction turns) at weight 1.
          targets: (prim.targets || []).map((t) => [attr(t, "POSITION", 3, pos[0].length) || pos[0].map(() => 0), attr(t, "NORMAL", 3, pos[0].length)]),
        }];
      }));
      const meshWeights = (doc.meshes || []).map((mesh) => mesh.weights || []);
      const cols = (m) => [0, 1, 2, 3].map((r) => [m[r], m[4 + r], m[8 + r], m[12 + r]]);
      const skins = (doc.skins || []).map((sk) => {
        const joints = sk.joints || [], inv = sk.inverseBindMatrices != null ? read(sk.inverseBindMatrices) : null;
        return { joints, inverse: inv && inv[1] === 16 ? joints.map((_, k) => cols(inv[0].slice(k * 16, k * 16 + 16))) : joints.map(() => ident) };
      });
      const animations = (doc.animations || []).map((an, i) => {
        const channels = [];
        let length = 0;
        for (const c of an.channels || []) {
          const tg = c.target || {}, path = tg.path, sm = (an.samplers || [])[c.sampler];
          if (tg.node == null || !["translation", "rotation", "scale", "weights"].includes(path) || !sm) continue;
          const times = read(sm.input), values = read(sm.output);
          if (!times || times[1] !== 1 || !values) continue;
          length = Math.max(length, times[0][times[0].length - 1] || 0);
          channels.push({ node: tg.node, path, times: times[0], values: values[0], interp: sm.interpolation || "LINEAR" });
        }
        return { name: an.name ? an.name : String(i), channels, length };
      });
      return { nodes, roots, meshes, meshWeights, skins, animations, mul, ident };
    }
    // The animated value of a channel at t seconds: w numbers (as game3d.rs).
    function sampleGltf(ch, t, w) {
      const turn = ch.path === "rotation";
      const n = ch.times.length, cubic = ch.interp === "CUBICSPLINE", per = cubic ? 3 * w : w;
      if (!n || ch.values.length < n * per) return null;
      const value = (k) => ch.values.slice(k * per + (cubic ? w : 0), k * per + (cubic ? w : 0) + w);
      if (t <= ch.times[0]) return value(0);
      if (t >= ch.times[n - 1]) return value(n - 1);
      let k = 0;
      while (k < n - 2 && ch.times[k + 1] <= t) k++;
      const t0 = ch.times[k], dt = Math.max(1e-6, ch.times[k + 1] - t0), u = Math.min(1, Math.max(0, (t - t0) / dt));
      const a = value(k);
      let b = value(k + 1), out;
      if (ch.interp === "STEP") out = a;
      else if (ch.interp === "CUBICSPLINE") {
        const ot = ch.values.slice(k * per + 2 * w, k * per + 3 * w), it = ch.values.slice((k + 1) * per, (k + 1) * per + w), u2 = u * u, u3 = u2 * u;
        out = a.map((x, i) => (2 * u3 - 3 * u2 + 1) * x + (u3 - 2 * u2 + u) * dt * ot[i] + (-2 * u3 + 3 * u2) * b[i] + (u3 - u2) * dt * it[i]);
      } else if (turn) {
        // Rotations: the shorter way round, at an even speed.
        let d = a.reduce((s, x, i) => s + x * b[i], 0);
        if (d < 0) { d = -d; b = b.map((x) => -x); }
        if (d > 0.9995) out = a.map((x, i) => x + (b[i] - x) * u);
        else { const th = Math.acos(d), sa = Math.sin((1 - u) * th) / Math.sin(th), sb = Math.sin(u * th) / Math.sin(th); out = a.map((x, i) => x * sa + b[i] * sb); }
      } else out = a.map((x, i) => x + (b[i] - x) * u);
      if (turn) { const l = Math.hypot(...out); if (l > 0) out = out.map((x) => x / l); }
      return out;
    }
    // A glTF model's parts: at rest, or `at` = [animation, seconds] (round and round).
    function poseGltf(model, at) {
      const { nodes, roots, meshes, skins, mul, ident } = model;
      const trs = nodes.map((n) => ({ matrix: n.matrix, t: n.t, r: n.r, s: n.s }));
      // Each node's morph target weights: animated, its own, or its mesh's.
      const morph = nodes.map((n) => n.weights || (n.mesh != null && model.meshWeights[n.mesh]) || []);
      const anim = at ? model.animations[at[0]] : null;
      if (anim) {
        const t = anim.length > 0 ? ((at[1] % anim.length) + anim.length) % anim.length : 0;
        for (const ch of anim.channels) {
          if (ch.path === "weights") {
            const node = nodes[ch.node], w = node && meshes[node.mesh] ? Math.max(0, ...meshes[node.mesh].map((p) => p.targets.length)) : 0;
            const v = w > 0 ? sampleGltf(ch, t, w) : null;
            if (v) morph[ch.node] = v;
            continue;
          }
          const n = trs[ch.node]; if (!n) continue;
          n.matrix = null;
          const v = sampleGltf(ch, t, ch.path === "rotation" ? 4 : 3);
          if (v) n[ch.path === "translation" ? "t" : ch.path === "rotation" ? "r" : "s"] = v;
        }
      }
      const trsMatrix = ({ t, r, s }) => {
        const [x, y, z, w] = r;
        const rot = [[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]];
        return [0, 1, 2].map((row) => [rot[row][0] * s[0], rot[row][1] * s[1], rot[row][2] * s[2], t[row]]).concat([[0, 0, 0, 1]]);
      };
      const world = new Array(nodes.length).fill(null), order = [], walk = roots.map((r) => [r, ident]);
      for (let seen = 0; walk.length && seen < 100000; seen++) {
        const [ni, parent] = walk.pop(); if (!nodes[ni]) break;
        const here = mul(parent, trs[ni].matrix || trsMatrix(trs[ni]));
        world[ni] = here;
        order.push(ni);
        for (const c of nodes[ni].children) walk.push([c, here]);
      }
      const parts = [];
      for (const ni of order) {
        const node = nodes[ni], prims = meshes[node.mesh]; if (!prims) continue;
        const place = world[ni] || ident, sk = skins[node.skin];
        // A skinned mesh follows its joints (its own node's place doesn't count).
        const js = sk ? sk.joints.map((j, k) => mul(world[j] || ident, sk.inverse[k] || ident)) : null;
        for (const base of prims) {
          // The corners (and directions) moved by the morph targets.
          let prim = base;
          if (base.targets.length) {
            const pos = base.pos.slice(), nrm = base.nrm && base.nrm.slice();
            base.targets.forEach(([moves, turns], k) => {
              const w = morph[ni][k] || 0; if (!w) return;
              for (let i = 0; i < pos.length; i++) pos[i] += w * moves[i];
              if (nrm && turns) for (let i = 0; i < nrm.length; i++) nrm[i] += w * turns[i];
            });
            prim = { ...base, pos, nrm };
          }
          const corners = prim.pos.length / 3;
          const mats = [];
          for (let i = 0; i < corners; i++) {
            if (!js || !prim.joints || !prim.weights) { mats.push(place); continue; }
            const m = [[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]];
            let total = 0;
            for (let k = 0; k < 4; k++) {
              const w = prim.weights[i * 4 + k], jm = js[prim.joints[i * 4 + k]];
              if (!jm || w === 0) continue;
              total += w;
              for (let r = 0; r < 4; r++) for (let c = 0; c < 4; c++) m[r][c] += jm[r][c] * w;
            }
            mats.push(total === 0 ? place : m);
          }
          const P = (i) => { const m = mats[i], p = [prim.pos[i * 3], prim.pos[i * 3 + 1], prim.pos[i * 3 + 2]]; return [0, 1, 2].map((r) => m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3]); };
          // A direction turns with its corner, but doesn't move.
          const D = (i) => { const m = mats[i], v = [prim.nrm[i * 3], prim.nrm[i * 3 + 1], prim.nrm[i * 3 + 2]]; return norm3([0, 1, 2].map((r) => m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])); };
          const Q = (i) => (prim.uv && prim.uv.length >= i * 2 + 2 ? [prim.uv[i * 2], prim.uv[i * 2 + 1]] : [0, 0]);
          const tris = [], o = prim.order;
          for (let k = 0; k + 2 < o.length; k += 3) { const t = [o[k], o[k + 1], o[k + 2]]; if (t.some((i) => i >= corners)) continue; tris.push({ p: t.map(P), uv: t.map(Q), n: prim.nrm ? t.map(D) : null }); }
          parts.push({ tris, rgba: prim.rgba, picture: prim.picture });
        }
      }
      return parts;
    }
    // A part of a picture multiplied by a colour, kept for the next frames:
    // the last ones used, up to 4 million pixels of them.
    let smooth2d = false, adds = false;
    // Draws with game.blend's way: "add" puts light on light.
    function lit(draw) {
      if (!adds) { draw(); return; }
      ctx.globalCompositeOperation = "lighter";
      draw();
      ctx.globalCompositeOperation = "source-over";
    }
    // A picture's part (sx, sy, sw, sh) over x, y, w, h. A width or height
    // below zero, of the part or of where it goes, mirrors it.
    // `turn` (radians, clockwise) turns it about its middle.
    function blit(img, sx, sy, sw, sh, x, y, w, h, turn = 0) {
      const fx = (sw < 0) !== (w < 0), fy = (sh < 0) !== (h < 0);
      if (sw < 0) { sx += sw; sw = -sw; }
      if (sh < 0) { sy += sh; sh = -sh; }
      if (w < 0) { x += w; w = -w; }
      if (h < 0) { y += h; h = -h; }
      const was = ctx.imageSmoothingEnabled;
      ctx.imageSmoothingEnabled = smooth2d;
      if (smooth2d) ctx.imageSmoothingQuality = "high";
      const moved = fx || fy || turn;
      if (moved) {
        ctx.save();
        ctx.translate(x + w / 2, y + h / 2);
        if (turn) ctx.rotate(turn);
        ctx.scale(fx ? -1 : 1, fy ? -1 : 1);
        x = -w / 2; y = -h / 2;
      }
      lit(() => ctx.drawImage(img, sx, sy, sw, sh, x, y, w, h));
      if (moved) ctx.restore();
      ctx.imageSmoothingEnabled = was;
    }
    const tints = new Map();
    let tintPixels = 0;
    function tinted(img, name, [sx, sy, sw, sh], fill) {
      const key = name + " " + sx + " " + sy + " " + sw + " " + sh + " " + fill;
      let c = tints.get(key);
      if (c) { tints.delete(key); tints.set(key, c); return c; }
      c = document.createElement("canvas");
      c.width = Math.max(1, Math.ceil(Math.abs(sw)));
      c.height = Math.max(1, Math.ceil(Math.abs(sh)));
      const g = c.getContext("2d");
      const put = () => g.drawImage(img, sx, sy, sw, sh, 0, 0, c.width, c.height);
      put();
      g.globalCompositeOperation = "multiply";
      g.fillStyle = fill;
      g.fillRect(0, 0, c.width, c.height);
      // (Only where the picture is: the fill covered its see-through parts too.)
      g.globalCompositeOperation = "destination-in";
      put();
      tints.set(key, c);
      tintPixels += c.width * c.height;
      for (const [k, old] of tints) {
        if (tintPixels <= 4e6 || old === c) break;
        tints.delete(k);
        tintPixels -= old.width * old.height;
      }
      return c;
    }
    // A picture inside a model, kept by its key.
    function pictureBytes(p) {
      if (!images.has(p.key)) { const img = new Image(); img.src = URL.createObjectURL(new Blob([p.data], { type: p.mime })); images.set(p.key, img); }
      const img = images.get(p.key);
      return img.complete && img.naturalWidth ? img : null;
    }
    // Start loading a model from the assets (once); models.get(name) has it when it's in.
    function ready(name) {
      // (Off the page, on Node, nothing loads: there's nowhere to draw it.)
      if (typeof document === "undefined") return false;
      if (/\.(obj|gltf|glb)$/i.test(name)) { loadModel(name); return !!models.get(name); }
      if (/\.(wav|mp3|ogg|m4a|aac|flac)$/i.test(name)) {
        if (typeof AudioContext === "undefined") return true;
        return !!soundClip(name).done;
      }
      return picture(name) != null;
    }
    // The page's sound. Browsers keep it off until the player first presses
    // a key or touches the page: sounds before that are skipped, not saved
    // up, but one that loops starts then.
    const loopsWaiting = new Set();
    function audioOn() {
      if (audio) return audio;
      audio = new AudioContext();
      const resume = () => { if (audio.state === "suspended") audio.resume(); };
      if (typeof addEventListener === "function") for (const e of ["keydown", "pointerdown", "pointerup"]) addEventListener(e, resume, true);
      audio.addEventListener?.("statechange", () => {
        if (audio.state !== "running") return;
        for (const go of loopsWaiting) go();
        loopsWaiting.clear();
      });
      return audio;
    }
    const soundSays = new Set(["volume", "loop", "side", "rate"]);
    // Everything that plays goes through one limiter: where sounds are too
    // loud together it turns them all down for a moment (cut off, they'd
    // crackle). A DynamicsCompressor also turns everything up by a fixed
    // amount (the Web Audio specification's makeup gain), undone here.
    let limiter = null;
    const speakers = () => {
      if (!limiter) {
        limiter = audio.createDynamicsCompressor();
        const over = -0.5, ratio = 20;
        for (const [k, v] of Object.entries({ threshold: over, knee: 0, ratio, attack: 0.001, release: 0.2 })) limiter[k].value = v;
        const back = audio.createGain();
        back.gain.value = 10 ** ((over - over / ratio) * 0.6 / 20);
        limiter.connect(back).connect(audio.destination);
      }
      return limiter;
    };
    // Whether a sound played now is heard (the first press may still be
    // turning the sound on).
    const heard = () => audio.state === "running" || !!(typeof navigator !== "undefined" && navigator.userActivation?.hasBeenActive);
    // Samples made in code (-1 to 1), or a WAV file's bytes, as a clip.
    function madeClip(list, rate) {
      audioOn();
      if (list.length > 12 && list[0] === 82 && list[1] === 73 && list[2] === 70 && list[3] === 70) {
        return audio.decodeAudioData(new Uint8Array(list).buffer).catch((e) => { writeErr(`can't play these samples: ${e.message}\n`); return null; });
      }
      if (!list.length) return Promise.resolve(null);
      const buf = audio.createBuffer(1, list.length, rate), to = buf.getChannelData(0);
      for (let i = 0; i < list.length; i++) {
        if (typeof list[i] !== "number") panic("can't play these samples: its samples are numbers, not " + show(list[i]));
        to[i] = Math.max(-1, Math.min(1, list[i])) || 0;
      }
      return Promise.resolve(buf);
    }
    // A sound of the assets, fetched and decoded once; `done` once it's in.
    function soundClip(name) {
      audioOn();
      let clip = sounds.get(name);
      if (!clip) {
        clip = fetch(assetUrl("assets/" + name))
          .then((r) => { if (!r.ok) throw new Error(r.status + " " + r.statusText); return r.arrayBuffer(); })
          .then((b) => audio.decodeAudioData(b))
          .catch((e) => { writeErr(`can't play the sound assets/${name}: ${e.message}\n`); return null; });
        clip.then(() => { clip.done = true; });
        sounds.set(name, clip);
      }
      return clip;
    }
    function loadModel(name) {
      if (!models.has(name)) {
        models.set(name, null);
        const fail = () => writeErr(`can't load the model assets/${name}\n`);
        if (/\.(gltf|glb)$/i.test(name)) {
          fetch(assetUrl("assets/" + name)).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(r.status))).then(async (bytes) => {
            // Buffers in files beside it are fetched first.
            const dir = name.includes("/") ? name.slice(0, name.lastIndexOf("/") + 1) : "", side = new Map();
            const u8 = new Uint8Array(bytes);
            if (!(u8[0] === 0x67 && u8[1] === 0x6c)) {
              for (const b of JSON.parse(new TextDecoder().decode(u8)).buffers || []) {
                if (b.uri && !b.uri.startsWith("data:")) { const f = dir + decodeURIComponent(b.uri), r = await fetch(assetUrl("assets/" + f)); side.set(f, new Uint8Array(await r.arrayBuffer())); }
              }
            }
            const model = loadGltf(name, bytes, (f) => side.get(f) || null);
            models.set(name, { rest: poseGltf(model, null), model });
          }).catch(fail);
        } else {
          fetch(assetUrl("assets/" + name)).then((r) => (r.ok ? r.text() : Promise.reject(r.status))).then((t) => models.set(name, { rest: [{ tris: parseObj(t), rgba: [204, 204, 204, 255], picture: null }], model: null }), fail);
        }
      }
    }
    // Each model's animation (as the program named it) and time: game.pose.
    const poses = new Map();
    function posed(name, loaded) {
      const p = poses.get(name);
      if (!p) return loaded.rest;
      if (!loaded.model) panic(`the model ${name} has no animations (a glTF model can have them; an OBJ file can't)`);
      const names = loaded.model.animations.map((a) => a.name);
      let k = names.indexOf(p[0]);
      if (k < 0 && /^\d+$/.test(p[0]) && +p[0] < names.length) k = +p[0];
      if (k < 0) panic(names.length ? `the model ${name} has no animation \`${p[0]}\` (it has ${names.join(", ")})` : `the model ${name} has no animations`);
      return poseGltf(loaded.model, [k, p[1]]);
    }
    const num = (x, d) => (x == null ? d : Number(x));
    // A light's options ({"shadows": false}: it casts none), given after
    // its colour or in its place.
    const lightColor = (c) => (c != null && typeof c === "object" && !Array.isArray(c) ? (c instanceof Map ? c.get("color") : c.color) : c);
    const quietLight = (...given) => given.some((o) => o != null && typeof o === "object" && !Array.isArray(o) && (o instanceof Map ? o.get("shadows") : o.shadows) === false);
    // At most eight; those that cast shadows first (the GPU's shadow maps go
    // to the first ones, and the order is the same everywhere).
    const addCasting = (list, light) => {
      if (list.length >= 8) return;
      const at = light[4] ? list.length : list.findIndex((l) => l[4]);
      list.splice(at < 0 ? list.length : at, 0, light);
    };
    const three = {
      viewport: (x, y, w, h) => { viewport3 = Number(w) > 0 && Number(h) > 0 ? [Number(x) || 0, Number(y) || 0, Number(w), Number(h)] : null; return null; },
      project: (x, y, z) => project3([num(x, 0), num(y, 0), num(z, 0)]),
      camera: (x, y, z, lx, ly, lz, fov) => { scene.eye = [x, y, z]; scene.look = [lx, ly, lz]; scene.fov = Math.min(170, Math.max(1, num(fov, 60))); return null; },
      light: (x, y, z, ambient, color) => { scene.light = norm3([x, y, z]); scene.ambient = Math.min(1, Math.max(0, num(ambient, 0.35))); scene.tint = tint(color); scene.lights = []; scene.lamps = []; return null; },
      // A spot: a lamp that shines towards a point, in a cone `angle` degrees across.
      spot: (x, y, z, ax, ay, az, angle, reach, color, opts) => {
        const at = [num(x, 0), num(y, 3), num(z, 0)], d = sub3([num(ax, 0), num(ay, 0), num(az, 0)], at);
        const aim = Math.hypot(...d) < 1e-4 ? [0, -1, 0] : norm3(d);
        const half = (Math.min(179, Math.max(1, num(angle, 45))) * Math.PI) / 360;
        addCasting(scene.lamps, [at, Math.max(0.01, num(reach, 8)), tint(lightColor(color)), [...aim, Math.cos(half)], quietLight(color, opts)]);
        return null;
      },
      lamp: (x, y, z, reach, color, opts) => {
        addCasting(scene.lamps, [[num(x, 0), num(y, 1), num(z, 0)], Math.max(0.01, num(reach, 5)), tint(lightColor(color)), null, quietLight(color, opts)]);
        return null;
      },
      addLight: (x, y, z, strength, color, opts) => {
        addCasting(scene.lights, [norm3([num(x, 0), num(y, 1), num(z, 0)]), Math.min(1, Math.max(0, num(strength, 0.5))), tint(lightColor(color)), null, quietLight(color, opts)]);
        return null;
      },
      pose: (name, which, secs) => { if (which == null) poses.delete(String(name)); else poses.set(String(name), [show(which), num(secs, 0)]); return null; },
      // The names, once the model has loaded (in a page that's a moment).
      animations: (name) => { if (ctx) loadModel(name); const l = models.get(name); return l && l.model ? l.model.animations.map((a) => a.name) : []; },
      // Bloom, tonemapping and exposure are the GPU's (native, WebGPU): the canvas leaves them out.
      // The shadow map's area is the GPU's; the canvas's shadows fall on planes.
      shadowArea: (_x, _y, _z, _r) => null,
      // Soft corners need the GPU's depth: natively and on WebGPU.
      occlusion: (_strength, _reach) => null,
      // Bounced light is gathered from the GPU's lit picture: natively and on WebGPU.
      bounce: (_strength, _reach) => null,
      skyLight: (sky, ground, strength) => {
        scene.skyLight = typeof sky === "string" && sky !== "none" && typeof ground === "string" ? [tint(sky), tint(ground), Math.min(1, Math.max(0, num(strength, 0.35)))] : null;
        return null;
      },
      fog: (color, start, end) => {
        const s = Math.max(0, num(start, 0)), e = num(end, 0);
        scene.fog = color != null && String(color) !== "none" && e > s ? [rgb(String(color)).slice(0, 3), s, e] : null;
        return null;
      },
      bloom: (_s) => null,
      // The canvas smooths its edges already.
      antialias: (_on) => null,
      focus: (_from, _to, _strength) => null,
      motionBlur: (_strength) => null,
      moving: (..._it) => null,
      // Colour grading runs as the GPU's picture goes on the screen (natively, WebGPU).
      grade: (_settings) => null,
      // How the GPU reads 3D pictures (natively, WebGPU); the canvas draws them its own way.
      // "smooth" or "pixel" (the default): how the pictures drawn after it are scaled.
      filtering: (mode) => { smooth2d = mode === "smooth"; return null; },
      blend: (mode) => { adds = mode === "add"; return null; },
      // Light shafts through fog need the GPU's shadow map (natively, WebGPU).
      volumetric: (_density) => null,
      // A reflection probe (natively and on WebGPU): the canvas reflects the sky.
      probe: (_x, _y, _z) => null,
      // Decals are laid on the GPU's triangles (natively, WebGPU).
      decal: (_picture, _x, _y, _z, _size, _nx, _ny, _nz, _angle) => null,
      // A panorama sky is drawn by the GPU (natively, WebGPU): the canvas shows the clear colour.
      sky: (_picture) => null,
      tonemap: (_m) => null,
      exposure: (_e) => null,
      shadows: (on) => { scene.shadows = on !== false && on != null; if (!scene.shadows) { scene.planes = []; scene.casters = []; scene.blockers = []; } return null; },
      material: (name, rec) => {
        const f = rec && typeof rec === "object" ? (rec instanceof Map ? Object.fromEntries(rec) : rec) : {};
        const picture = typeof f.picture === "string" && f.picture ? f.picture : null;
        const rgba = typeof f.color === "string" ? rgb(f.color) : picture ? [255, 255, 255, 255] : [204, 204, 204, 255];
        const clamp = (x, d) => Math.min(1, Math.max(0, x == null ? d : Number(x)));
        // "transmission" (glass that bends what's behind it, natively and on
        // WebGPU) is see-through here, unbent.
        rgba[3] = Math.round(rgba[3] * clamp(f.opacity, 1) * (1 - 0.6 * clamp(f.transmission, 0)));
        // "emissive": a strength (its own colour glows that much), or the colour it glows.
        const emissive = typeof f.emissive === "string" ? rgb(f.emissive).slice(0, 3).map((v, k) => (rgba[k] > 5 ? Math.min(4, v / rgba[k]) : v / 255)) : [0, 1, 2].map(() => Math.max(0, num(f.emissive, 0)));
        materials.set(String(name), { rgba, picture, repeat: Math.max(0, num(f.repeat, 0)), roughness: clamp(f.roughness, 0.5), metalness: clamp(f.metalness, 0), emissive, casts: f.shadow !== false });
        return null;
      },
      cube: (x, y, z, s, c, spin) => { const t = placed3(boxTris([x, y, z], [s, s, s], num(spin, 0), grid(c, num(s, 1), false, [num(x, 0), num(y, 0), num(z, 0)]), repeatOf(c))), mid = at3([x, y, z]); cast(t, mid, c); emit(t, c, mid); return null; },
      box: (x, y, z, w, h, d, c, spin) => { const t = placed3(boxTris([x, y, z], [w, h, d], num(spin, 0), grid(c, Math.max(num(w, 1), num(h, 1), num(d, 1)), false, [num(x, 0), num(y, 0), num(z, 0)]), repeatOf(c))), mid = at3([x, y, z]); cast(t, mid, c); emit(t, c, mid); return null; },
      sphere: (x, y, z, r, c) => {
        const t = sphereTris([x, y, z], r), rep = repeatOf(c);
        // A repeating picture goes round it by its circumference, and over it by half that.
        if (rep > 0) { const su = times(2 * Math.PI * r, rep), sv = times(Math.PI * r, rep); for (const tri of t) tri.uv = tri.uv.map(([u, v]) => [u * su, v * sv]); }
        const moved = placed3(t), mid = at3([x, y, z]); cast(moved, mid, c); emit(moved, c, mid); return null; },
      plane: (x, y, z, w, d, c) => {
        const hw = w / 2, hd = d / 2;
        // The picture's top is the far side (towards -z).
        const g = grid(c, 2 * Math.max(hw, hd), true, [x, y, z]);
        // Tilted or moved by game.rotate and the rest: a flat shape like any
        // other (it casts a shadow; the ground's shadows don't fall on it).
        if (turned3()) { const t = placed3(quad([x - hw, y, z + hd], [x + hw, y, z + hd], [x + hw, y, z - hd], [x - hw, y, z - hd], g, [], repeatOf(c))); cast(t, null, c); emit(t, c, null); return null; }
        emit(quad([x - hw, y, z + hd], [x + hw, y, z + hd], [x + hw, y, z - hd], [x - hw, y, z - hd], g, [], repeatOf(c)), c, null, null, { flat: y });
        scene.flats.push([y, x - hw, x + hw, z - hd, z + hd]);
        if (scene.shadows && hw > 0 && hd > 0) scene.planes.push({ at: [x, y, z], half: [hw, hd], c, g, rk: [times(2 * hw, repeatOf(c)), times(2 * hd, repeatOf(c))] });
        return null;
      },
      // game.mesh(points, triangles, colour): points are x, y, z after each
      // other; each three of triangles are one's points, counter-clockwise
      // from the side it faces. A picture is laid on it from above.
      mesh: (points, triangles, c) => {
        const ps = Array.isArray(points) ? points.map((v) => num(v, 0)) : [], ix = Array.isArray(triangles) ? triangles : [], rep = repeatOf(c);
        const corner = (i) => (i * 3 + 2 < ps.length ? [ps[i * 3], ps[i * 3 + 1], ps[i * 3 + 2]] : null);
        const t = [];
        for (let k = 0; k + 2 < ix.length; k += 3) {
          const p = [corner(num(ix[k], 0)), corner(num(ix[k + 1], 0)), corner(num(ix[k + 2], 0))];
          if (p.some((q) => !q)) continue;
          // Lit from the side it faces (its winding), as a box's faces are.
          const n = norm3(cross3(sub3(p[1], p[0]), sub3(p[2], p[0])));
          t.push({ p, uv: p.map((q) => [times(q[0], rep), times(q[2], rep)]), n: [n, n, n] });
        }
        const moved = placed3(t); cast(moved, null, c); emit(moved, c, null); return null;
      },
      // A line through points (x, y, z after each other), so many pixels wide
      // wherever it is, hidden behind what's in front of it; "0.3 0.2" dashes
      // it (metres drawn, metres left out). A ribbon that faces the eye, as
      // game3d.rs's line_tris makes it.
      line3d: (points, c, width, dash) => {
        const wide = num(width, 2), tall = viewport3 ? viewport3[3] : H, ps = Array.isArray(points) ? points.map((v) => num(v, 0)) : [];
        if (!(wide > 0) || !(tall > 0)) return null;
        const pts = [];
        for (let i = 0; i + 2 < ps.length; i += 3) pts.push(at3([ps[i], ps[i + 1], ps[i + 2]]));
        const eye = scene.eye, f = norm3(sub3(scene.look, eye)), half = (wide * Math.tan((scene.fov * Math.PI) / 360)) / tall;
        const toward = (p, q, k) => [0, 1, 2].map((i) => p[i] + (q[i] - p[i]) * k);
        const t = [];
        const piece = (p, q, first, last) => {
          const dp = dot3(sub3(p, eye), f), dq = dot3(sub3(q, eye), f);
          if (dp < NEAR && dq < NEAR) return;
          // Cut where it goes behind the eye.
          if (dp < NEAR) p = toward(p, q, (NEAR - dp) / (dq - dp));
          else if (dq < NEAR) q = toward(q, p, (NEAR - dq) / (dp - dq));
          let along = sub3(q, p), side = cross3(along, sub3(eye, p));
          if (dot3(side, side) < 1e-16) return;
          along = norm3(along); side = norm3(side);
          const end = (p, out) => {
            const h = half * Math.max(NEAR, dot3(sub3(p, eye), f));
            p = p.map((v, k) => v + along[k] * h * out);
            p = toward(p, eye, Math.min(0.5, (h * 1.5) / Math.max(1e-6, Math.hypot(...sub3(eye, p))) + 0.001));
            return [p.map((v, k) => v + side[k] * h), p.map((v, k) => v - side[k] * h)];
          };
          const a = end(p, first ? -1 : 0), b = end(q, last ? 1 : 0), uv = [[0, 0], [0, 0], [0, 0]];
          t.push({ p: [a[0], a[1], b[1]], uv, n: null }, { p: [a[0], b[1], b[0]], uv, n: null });
        };
        // Dashes: drawn, left out, drawn... in metres (one number is both).
        let ds = typeof dash === "string" ? dash.trim().split(/\s+/).map(Number).filter((d) => !Number.isNaN(d)).map((d) => Math.max(0, d)) : [];
        if (ds.length % 2) ds = [...ds, ...ds];
        const solid = ds.reduce((a, b) => a + b, 0) < 1e-4;
        let k = 0, left = ds[0] ?? 0, made = 0;
        for (let i = 1; i < pts.length; i++) {
          const a = pts[i - 1], b = pts[i], len = Math.hypot(...sub3(b, a));
          if (len < 1e-6) continue;
          // In pieces, so where the canvas sorts triangles it sorts among the shapes.
          const most = Math.max(0.5, len / 200);
          let s = 0;
          while (s < len && made++ < 20000) {
            const step = Math.min(solid ? len : left, len - s, most);
            if ((solid || k % 2 === 0) && step > 0) piece(toward(a, b, s / len), toward(a, b, Math.min(1, (s + step) / len)), s === 0 && i > 1, s + step >= len && i + 1 < pts.length);
            s += step;
            if (!solid) { left -= step; if (left <= 1e-6) { k = (k + 1) % ds.length; left = ds[k]; } }
          }
        }
        if (t.length) emit(t, String(c), null, null, { unlit: true });
        return null;
      },
      // A picture's part in 3D, turned to the eye (game3d.rs's card and puff):
      // a card stands at its place, cut out; a puff is round its place, soft.
      card: (...a) => {
        const k = cutOut(a);
        if (!k) return null;
        const d = [scene.eye[0] - k.at[0], 0, scene.eye[2] - k.at[2]], across = dot3(d, d) < 1e-8 ? viewWays()[0] : norm3([d[2], 0, -d[0]]);
        emit(k.quad(across, [0, 1, 0], 0, 1), null, null, { rgba: [255, 255, 255, 255], img: k.img }, { over: k.over, cut: true });
        return null;
      },
      puff: (...a) => {
        const k = cutOut(a);
        if (!k) return null;
        const [r, u] = viewWays(), sn = Math.sin(num(a[10], 0)), cs = Math.cos(num(a[10], 0));
        const across = r.map((v, i) => v * cs - u[i] * sn), up = u.map((v, i) => v * cs + r[i] * sn);
        emit(k.quad(across, up, -0.5, 0.5), null, null, { rgba: [255, 255, 255, 255], img: k.img }, { over: k.over, soft: k.over[3] / 255 });
        return null;
      },
      push: () => { transform3("push", []); return null; },
      pop: () => { transform3("pop", []); return null; },
      translate: (...a) => { transform3("translate", a); return null; },
      rotate: (...a) => { transform3("rotate", a); return null; },
      scaleBy: (...a) => { transform3("scaleBy", a); return null; },
      // A model from the assets (Wavefront OBJ, or glTF in parts with their
      // own colours and pictures); drawn once it has loaded.
      model: (name, x, y, z, scale, spin, c) => {
        if (!ctx) return null;
        loadModel(name);
        const loaded = models.get(name);
        if (!loaded) return null;
        const parts = posed(name, loaded);
        const k = num(scale, 1), sn = Math.sin(num(spin, 0)), cs = Math.cos(num(spin, 0));
        const place = (p) => { const px = p[0] * k, py = p[1] * k, pz = p[2] * k; return [x + px * cs + pz * sn, y + py, z - px * sn + pz * cs]; };
        for (const part of parts) {
          const turn = (v) => [v[0] * cs + v[2] * sn, v[1], -v[0] * sn + v[2] * cs];
          const moved = placed3(part.tris.map((t) => ({ p: t.p.map(place), uv: t.uv, n: t.n ? t.n.map(turn) : null })));
          cast(moved, null, c);
          // A colour (or picture) in the call is the whole model's.
          if (c != null) { emit(moved, c); continue; }
          const img = part.picture ? (part.picture.file ? picture(part.picture.file) : pictureBytes(part.picture)) : null;
          emit(moved, null, null, { rgba: part.rgba, img });
        }
        return null;
      },
    };

    const api = {
      run,
      _embed: embed,
      inspect: (f) => { inspector.values = f; return null; },
      // A see-through colour ("#FFFFFF/0", "transparent") clears to it: what's
      // under the game's box (a page's dots) shows through.
      clear: (c) => { tris3 = []; sky3 = tint(c); if (ctx) { ctx.clearRect(0, 0, W, H); ctx.fillStyle = col(c); ctx.fillRect(0, 0, W, H); } return null; },
      rect: (x, y, w, h, c) => { if (ctx) { ctx.fillStyle = col(c); lit(() => ctx.fillRect(x, y, w, h)); } return null; },
      // (No radius, or a negative one, draws nothing; canvas would throw.)
      circle: (x, y, r, c) => {
        if (ctx && r > 0) { ctx.fillStyle = col(c); ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); lit(() => ctx.fill()); }
        return null;
      },
      line: (x1, y1, x2, y2, c, w) => {
        if (ctx) { ctx.strokeStyle = col(c); ctx.lineWidth = w ?? 2; ctx.beginPath(); ctx.moveTo(x1, y1); ctx.lineTo(x2, y2); lit(() => ctx.stroke()); }
        return null;
      },
      // `size` is the line height; letters are monospace, 0.6 of it wide,
      // unless game.font chose a font.
      text: (t, x, y, size, c) => {
        if (ctx) { ctx.fillStyle = col(c); ctx.textBaseline = "top"; ctx.font = fontCss(size); ctx.fillText(show(t), x, y + size * 0.1); }
        return null;
      },
      // game.font("Georgia"), a font file of the assets ("fonts/Geist.ttf"),
      // or the theme's "heading" or "body" font, at a weight; "" is the default.
      font: (name, weight) => {
        let n = String(name ?? "").trim();
        if (n === "heading") n = String(themeValue("headingFont") ?? themeValue("font") ?? "");
        else if (n === "body") n = String(themeValue("font") ?? "");
        if (!n) { gameFont = null; return null; }
        const w = Math.round(Math.min(1000, Math.max(1, Number(weight ?? 400) || 400)));
        let family = n;
        if (/\.(ttf|otf|woff2?)$/i.test(n)) {
          const path = n.startsWith("assets/") ? n : "assets/" + n;
          family = n.split("/").pop().replace(/\.[^.]+$/, "");
          if (!gameFontFiles.has(path) && typeof FontFace === "function" && typeof document !== "undefined") {
            gameFontFiles.add(path);
            const face = new FontFace(family, `url("${assetUrl(path)}")`, { weight: "1 1000" });
            face.load().then((f) => document.fonts.add(f), (e) => console.warn("the font " + path + " could not load: " + e));
          }
        }
        const generic = ["serif", "sans-serif", "monospace", "system-ui", "cursive"].includes(family);
        gameFont = { family: generic ? family : JSON.stringify(family), weight: w };
        return null;
      },
      // How wide text is at a size, in the font game.text draws with.
      textWidth: (t, size) => {
        const s = show(t), n = Number(size) || 0;
        // (Before the game's canvas, a canvas of its own measures.)
        const m = ctx ?? (typeof document !== "undefined" && document.createElement ? (measurer ??= document.createElement("canvas").getContext("2d")) : null);
        if (!gameFont || !m) return [...s].length * n * 0.6;
        m.font = fontCss(n);
        return m.measureText(s).width;
      },
      image: (name, x, y, w, h) => {
        if (!ctx) return null;
        const img = picture(name);
        if (img) blit(img, 0, 0, img.naturalWidth, img.naturalHeight, x, y, w ?? img.naturalWidth, h ?? img.naturalHeight);
        return null;
      },
      // A part of a picture (a frame of a sprite sheet): sw x sh pixels from
      // (sx, sy), drawn at x, y and stretched to w x h (its own size if left out).
      // A colour multiplies it (white becomes the colour; black stays).
      sprite: (name, sx, sy, sw, sh, x, y, w, h, color, turn) => {
        if (!ctx) return null;
        const img = picture(name);
        if (img && color != null) {
          const [r, g, b, a] = rgb(color), was = ctx.globalAlpha;
          ctx.globalAlpha = was * a / 255;
          const aw = Math.abs(sw), ah = Math.abs(sh);
          // (White is only its opacity: no copy to make.)
          if (r === 255 && g === 255 && b === 255) blit(img, sx, sy, sw, sh, x, y, w ?? aw, h ?? ah, turn ?? 0);
          else {
          const part = tinted(img, name, [Math.min(sx, sx + sw), Math.min(sy, sy + sh), aw, ah], `rgb(${r},${g},${b})`);
          // (The copy is the part alone, so mirroring is the signs' to say.)
          blit(part, sw < 0 ? part.width : 0, sh < 0 ? part.height : 0, sw < 0 ? -part.width : part.width, sh < 0 ? -part.height : part.height, x, y, w ?? aw, h ?? ah, turn ?? 0);
          }
          ctx.globalAlpha = was;
        } else if (img) blit(img, sx, sy, sw, sh, x, y, w ?? Math.abs(sw), h ?? Math.abs(sh), turn ?? 0);
        return null;
      },
      // An MP4 from the assets, drawn from a <video> the page doesn't show.
      // It starts the first time it's drawn. A browser only lets it make a
      // sound after the player first presses a key or touches the page, so
      // until then it plays without.
      video: (name, x, y, w, h) => {
        if (!ctx) return null;
        let v = videos.get(name);
        if (!v) {
          v = document.createElement("video");
          v.playsInline = true;
          v.preload = "auto";
          v.onerror = () => writeErr(`can't play the video assets/${name}\n`);
          v.src = assetUrl("assets/" + name);
          videos.set(name, v);
          const on = audio && audio.state === "running";
          v.muted = !on;
          v.play().catch(() => { v.muted = true; v.play().catch(() => {}); });
        }
        if (v.readyState >= 2) ctx.drawImage(v, x, y, w ?? v.videoWidth, h ?? v.videoHeight);
        return null;
      },
      videoTime: (name) => { const v = videos.get(name); return v ? v.currentTime : 0; },
      videoDone: (name) => { const v = videos.get(name); return v ? v.ended : false; },
      // A WAV (or any file the browser decodes) from the assets, or samples
      // made in code, played once or looped. Gives what stops it and moves
      // its volume, or where it's heard (over 5 ms at least: at once would
      // click).
      sound: (what, how) => {
        // (No game on the page is needed: a button's click may play one.)
        if (typeof AudioContext === "undefined") return { stop: () => null, volume: () => null, side: () => null };
        const clamp = (n, lo, hi) => Math.max(lo, Math.min(hi, Number(n) || 0));
        const h = how !== null && typeof how === "object" ? how : { volume: how };
        for (const k of Object.keys(h)) if (!soundSays.has(k)) { soundSays.add(k); writeErr(`game.sound has no option "${k}" (it has "volume", "loop", "side" and "rate")\n`); }
        const loop = h.loop === true;
        const clip = Array.isArray(what) || ArrayBuffer.isView(what) ? madeClip(what, h.rate == null ? 44100 : clamp(h.rate, 8000, 96000)) : soundClip(what);
        let volume = h.volume == null ? 1 : clamp(h.volume, 0, 1), gain = null, src = null, stopped = false;
        // Each ear's own loudness, once it's asked for: the near one's stays,
        // the far one's falls (as damn-rt/src/sound.rs). `ears` holds them.
        let side = h.side == null ? 0 : clamp(h.side, -1, 1), ears = null;
        const ear = (k, at) => (k ? at : -at) >= 0 ? 1 : Math.max(0, Math.cos(Math.abs(at) * Math.PI / 2));
        const split = () => {
          const two = audio.createGain(), apart = audio.createChannelSplitter(2), join = audio.createChannelMerger(2);
          two.channelCount = 2;
          two.channelCountMode = "explicit";
          gain.disconnect();
          gain.connect(two).connect(apart);
          ears = [0, 1].map((k) => { const g = audio.createGain(); g.gain.value = ear(k, side); apart.connect(g, k); g.connect(join, 0, k); return g.gain; });
          join.connect(speakers());
        };
        // (Where it is now, while it moves: [from, to, since, over].)
        let going = null;
        const sideNow = () => (going && audio.currentTime < going[2] + going[3] ? going[0] + (going[1] - going[0]) * (audio.currentTime - going[2]) / going[3] : side);
        const aside = (to, secs) => {
          const from = sideNow(), t = audio ? audio.currentTime : 0, over = Math.max(secs, 0.005);
          side = to;
          if (!gain) return;
          if (!ears) { const at = side; side = from; split(); side = at; }
          going = [from, to, t, over];
          const steps = Math.min(64, Math.max(1, Math.ceil(over * 60)));
          for (const k of [0, 1]) {
            ears[k].cancelScheduledValues(t);
            ears[k].setValueAtTime(ear(k, from), t);
            for (let i = 1; i <= steps; i++) ears[k].linearRampToValueAtTime(ear(k, from + (to - from) * i / steps), t + over * i / steps);
          }
        };
        const start = (buf) => {
          if (stopped) return;
          src = audio.createBufferSource();
          gain = audio.createGain();
          src.buffer = buf;
          src.loop = loop;
          gain.gain.value = volume;
          src.connect(gain);
          if (side === 0) gain.connect(speakers()); else split();
          src.start();
        };
        const on = heard();
        clip.then((buf) => {
          if (!buf) return;
          if (on || audio.state === "running" && loop) start(buf);
          else if (loop) loopsWaiting.add(() => start(buf));
        });
        const fade = (to, secs) => {
          volume = to;
          if (!gain) return;
          const t = audio.currentTime;
          gain.gain.cancelScheduledValues(t);
          gain.gain.setValueAtTime(gain.gain.value, t);
          gain.gain.linearRampToValueAtTime(to, t + Math.max(secs, 0.005));
        };
        return {
          stop: () => {
            if (stopped) return null;
            stopped = true;
            fade(0, 0);
            if (src) src.stop(audio.currentTime + 0.01);
            return null;
          },
          volume: (to, secs) => { if (!stopped) fade(clamp(to, 0, 1), Math.max(0, Number(secs) || 0)); return null; },
          side: (to, secs) => { if (!stopped) aside(clamp(to, -1, 1), Math.max(0, Number(secs) || 0)); return null; },
        };
      },
      // A square wave, faded in and out over 5 ms (the same on every target).
      tone: (freq, secs, volume) => {
        if (typeof AudioContext === "undefined") return null;
        audioOn();
        if (!heard()) return null;
        const t = audio.currentTime, end = t + Math.max(secs, 0.01), v = volume ?? 0.3;
        const osc = audio.createOscillator(), gain = audio.createGain();
        osc.type = "square";
        osc.frequency.value = freq;
        gain.gain.setValueAtTime(0, t);
        gain.gain.linearRampToValueAtTime(v * 0.5, t + 0.005);
        gain.gain.setValueAtTime(v * 0.5, end - 0.005);
        gain.gain.linearRampToValueAtTime(0, end);
        osc.connect(gain).connect(speakers());
        osc.start(t);
        osc.stop(end);
        return null;
      },
      touches: () => touches.size,
      touchX: (i) => [...touches.values()][i]?.[0] ?? 0,
      touchY: (i) => [...touches.values()][i]?.[1] ?? 0,
      keyDown: (k) => down.has(k),
      keyPressed: (k) => pressed.has(k),
      keysDown: () => [...down],
      keysPressed: () => [...pressed],
      frame: () => frames,
      mouseButton: (b) => mbuttons.has(b),
      mouseButtonPressed: (b) => mbpressed.has(b),
      pads: () => pads.length,
      padName: (i) => pads[i]?.id ?? "",
      midiStart: () => midiStart(),
      midis: () => midiIns.length,
      midiName: (i) => midiIns[i]?.port.name ?? "",
      midiBytes: (i) => { const m = midiIns[i]; if (!m) return []; const out = m.bytes; m.bytes = []; return out; },
      padButton: (i, b) => pads[i]?.buttons[b]?.value ?? 0,
      padAxis: (i, a) => pads[i]?.axes[a] ?? 0,
      padPressed: (i, b) => (pads[i]?.buttons[b]?.value ?? 0) > 0.5 && !((padsBefore[i]?.[b] ?? 0) > 0.5),
      mouseX: () => mx, mouseY: () => my, mouseDown: () => mdown, mousePressed: () => mpressed, wheel: () => wheel, drops: () => drops, filesOver: () => filesOver,
      // A model or picture of the assets: whether it has loaded (asking
      // starts fetching it), and fetching several before they're drawn.
      loaded: (name) => ready(String(name)),
      // Lets go of a picture, a sound or a model (drawing it again loads it again).
      unload: (name) => {
        const n = String(name);
        images.delete(n); sounds.delete(n); models.delete(n);
        for (const [k, c] of tints) if (k.startsWith(n + " ")) { tints.delete(k); tintPixels -= c.width * c.height; }
        return null;
      },
      preload: (names) => { for (const n of Array.isArray(names) ? names : []) ready(String(n)); return null; },
      width: () => W, height: () => H,
      // The canvas draws the 3D a triangle at a time: no per-pixel effects.
      gpu: () => false,
      minSize: (w, h) => { minW = Math.max(0, Number(w) || 0); minH = Math.max(0, Number(h) || 0); return null; },
      // game.snapshot((png) -> ...): the picture of this frame once it's drawn
      // (in a page, the next game view to draw), as the bytes of a PNG file.
      snapshot: (f) => { if (typeof f === "function") snapshots.push(f); return null; },
      scale: () => scale,
      time: () => (start ? (performance.now() - start) / 1000 : 0),
      ui: (name, x, y, w, h, props) => gameUi.ui(name, x, y, w, h, props),
      uiLayout: (name, w, h, props) => gameUi.layoutOf(name, w, h, props),
      component: (name, make) => gameUi.component(name, make),
      // For game.ui: what it draws with, and the press it answers.
      cursor: (c, hx, hy, fps) => {
        const hot = [Number(hx) || 0, Number(hy) || 0];
        if (Array.isArray(c)) cursor = { name: "", pictures: c.map(String), hot, fps: fps === undefined || fps === null ? 10 : Number(fps) };
        else if (String(c).includes(".")) cursor = { name: "", pictures: [String(c)], hot, fps: 0 };
        else cursor = { name: String(c ?? "default").trim().toLowerCase(), pictures: [], hot: [0, 0], fps: 0 };
        return null;
      },
      theme: (light, dark) => { themeLight = light ?? null; themeDark = dark ?? null; return null; },
      _setup: () => [...setupMade.values()],
      _setupAgain: (list) => {
        for (const [k, a] of Array.isArray(list) ? list : []) if (k === "material" || k === "preload") api[k](...a);
        return null;
      },
      _draw: () => ({ ctx, picture, shade, col, role, themeValue, wantCursor: (c) => { cursorUi = c; }, mouse: () => [mx, my, mpressed, mdown], used: () => { mpressed = false; }, typed: () => { const t = typed; typed = ""; return t; }, field: (x, y, w, h) => { fields.push([x, y, w, h]); }, typing: (on) => { typing = on; }, shift: () => down.has("ShiftLeft") || down.has("ShiftRight") }),
      ...three,
    };
    // 3D goes under 2D: the triangles so far are drawn before any 2D drawing.
    const queries = new Set(["run", "clear", "keyDown", "keyPressed", "keysDown", "keysPressed", "frame", "mouseButton", "mouseButtonPressed", "pads", "padName", "padButton", "padAxis", "padPressed", "mouseX", "mouseY", "mouseDown", "mousePressed", "wheel", "touches", "touchX", "touchY", "width", "height", "time", "videoTime", "videoDone", "uiLayout", "component", "sound", "tone", "_draw", "_embed",
      // What only asks or sets (no drawing) leaves the 3D so far undrawn, so
      // 3D after it still meets it by depth.
      "_setup", "_setupAgain", "gpu", "loaded", "preload", "unload", "textWidth", "minSize", "cursor", "theme", "midiStart", "midis", "midiName", "midiBytes", ...Object.keys(three)]);
    for (const k of Object.keys(api)) {
      if (queries.has(k)) continue;
      const f = api[k];
      api[k] = (...a) => { flush3(); return f(...a); };
    }
    // In a view's WebGPU frame, its game.* calls go to the renderer. A
    // font is the page's: its theme's "body" or "heading", or a file of its
    // assets, loaded as the 2D canvas loads it, then named by its family.
    for (const k of Object.keys(api)) {
      if (gpuLocal.has(k)) continue;
      const f = api[k];
      // (Sounds are played by the page here too, so it loads them.)
      const isSound = (n) => /\.(wav|mp3|ogg|m4a|aac|flac)$/i.test(String(n));
      if (k === "loaded" || k === "unload") {
        api[k] = (n) => (gpuOn && !isSound(n) ? gpuCall(k, [n]) : f(n));
        continue;
      }
      if (k === "material" || k === "preload") {
        api[k] = (...a) => {
          const key = k === "material" ? k + ":" + String(a[0]) : k + ":" + JSON.stringify(a[0]);
          try { setupMade.set(key, [k, JSON.parse(JSON.stringify(a))]); } catch {}
          if (gpuOn && k === "preload") {
            const names = Array.isArray(a[0]) ? a[0] : [];
            f(names.filter(isSound));
            return gpuCall(k, [names.filter((n) => !isSound(n))]);
          }
          return gpuOn ? gpuCall(k, a) : f(...a);
        };
        continue;
      }
      if (k === "font") {
        api[k] = (...a) => {
          if (!gpuOn) return f(...a);
          f(...a);
          const family = gameFont ? (gameFont.family.startsWith('"') ? JSON.parse(gameFont.family) : gameFont.family) : "";
          return gpuCall(k, [family, gameFont ? gameFont.weight : a[1]]);
        };
        continue;
      }
      api[k] = (...a) => (gpuOn ? gpuCall(k, a) : f(...a));
    }
    return api;
  })();

  // ---------- a game's components (game.ui) ----------
  // The same rules as the native runtime (damn-rt/src/game_ui.rs, laid
  // out there by Taffy): Column stacks and stretches, Row lines up and
  // centres, unless justify and align say otherwise, spacing is the gap;
  // padding (by side too), width and height (outer) on any view; Text is `size` tall and 0.6 of it wide per letter; a Button is its
  // label at 16 plus 16 on each side and 10 above and below; a Spacer takes
  // its size, or an equal share of what's left; nothing shrinks.
  const gameUi = (() => {
    const makers = {};
    const instances = new Map();
    const component = (name, make) => { makers[name] = make; return null; };
    const txt = (v) => (typeof v === "string" ? v : show(v));
    const num = (v) => (typeof v === "number" ? v : null);
    function instance(cls, props, place, seen) {
      const old = instances.get(place);
      let obj;
      if (old && old[0] === cls) {
        obj = old[1];
        obj.__set_props(props);
      } else {
        const make = makers[cls];
        if (!make) panic("there is no component `" + cls + "`");
        obj = make(props);
      }
      seen.set(place, [cls, obj]);
      return obj.render();
    }
    function resolve(v, place, seen) {
      if (v === null || v === undefined) return null;
      if (v.t === "comp") return resolve(instance(v.cls, v.props, place, seen), place + "." + v.cls, seen);
      if (v.t !== "el") panic("a view must be a view or a component, not `" + v.t + "`");
      const children = [];
      const keys = new Set();
      [...iter(v.children)].forEach((c, i) => {
        let at = place + "/" + i;
        if (c && c.key !== null && c.key !== undefined) {
          const k = place + "/#" + show(c.key);
          if (!keys.has(k)) { keys.add(k); at = k; }
        }
        const r = resolve(c, at, seen);
        if (r) children.push(r);
      });
      return { name: v.name, a: v.a || {}, values: [...iter(v.values)], children, on: v.on || {} };
    }
    function render(cls, props) {
      const seen = new Map();
      const place = "." + cls;
      const tree = instance(cls, props, place, seen);
      const view = resolve(tree, place + "." + cls, seen);
      for (const p of [...instances.keys()]) {
        if (p === place || p.startsWith(place + ".") || p.startsWith(place + "/")) instances.delete(p);
      }
      for (const [p, e] of seen) instances.set(p, e);
      return view;
    }
    const containers = new Set(["Column", "Row", "Card", "ListView", "Screen", "ScrollView", "Stack"]);
    const label = (v) => (v.a.label !== undefined && v.a.label !== null ? txt(v.a.label) : v.values.length ? txt(v.values[0]) : "");
    const textSize = (v) => num(v.a.size) ?? 16;
    // padding={12}, or by side as CSS writes it: [top, right, bottom, left].
    const pad = (v) => {
      const p = v.a.padding;
      if (typeof p === "string") {
        const n = p.trim().split(/\s+/).map((w) => parseFloat(w)).filter((k) => !Number.isNaN(k));
        return n.length === 1 ? [n[0], n[0], n[0], n[0]] : n.length === 2 ? [n[0], n[1], n[0], n[1]] : n.length === 3 ? [n[0], n[1], n[2], n[1]] : n.length === 4 ? n : [0, 0, 0, 0];
      }
      const k = num(p) ?? (v.name === "Card" ? 12 : 0);
      return [k, k, k, k];
    };
    // Where the children start and how much more goes between them, for the
    // room left over (justify).
    const spread = (v, room, n) => {
      const j = v.a.justify, r = Math.max(0, room);
      if (j === "center") return [room / 2, 0];
      if (j === "end") return [room, 0];
      if (j === "between") return [0, n > 1 ? r / (n - 1) : 0];
      if (j === "around") return n ? [r / n / 2, r / n] : [0, 0];
      if (j === "evenly") return [r / (n + 1), r / (n + 1)];
      return [0, 0];
    };
    // shadow="0 8 24 #1c191722": layers of [across, down, blur, spread, colour].
    const shadowsOf = (t) => {
      const out = [];
      for (const layer of t.split(",")) {
        const parts = layer.trim().split(/\s+/), n = [];
        if (parts.includes("inset")) continue;
        while (parts.length && /^-?[\d.]+(px)?$/.test(parts[0])) n.push(parseFloat(parts.shift()));
        if (!n.length) continue;
        const [x, y, blur, more] = n.length === 1 ? [0, 0, n[0], 0] : n.length === 2 ? [0, n[0], n[1], 0] : [n[0], n[1], n[2], n[3] ?? 0];
        out.push([x, y, Math.max(0, blur), more, parts[0] || "#00000033"]);
      }
      return out;
    };
    const imageName = (v) => (v.a.src !== undefined && v.a.src !== null ? txt(v.a.src) : v.values.length ? txt(v.values[0]) : "");
    const letters = (s) => [...s].length;
    // A Text with a width wraps at spaces to fit inside it (a word longer than
    // a line is cut); lines are its size apart plus a quarter.
    function lines(v) {
      const t = v.values.map(txt).join(""), s = textSize(v), w = num(v.a.width);
      if (w === null) return [t];
      // As wide as the font draws it (game.font), with a hair to spare.
      const [, pr, , pl] = pad(v), room = w - pl - pr + s * 0.6e-6, fits = (x) => game.textWidth(x, s) <= room, out = [];
      for (const para of t.split("\n")) {
        let line = "";
        for (let word of para.split(" ")) {
          while (!fits(word) && letters(word) > 1) {
            if (line) { out.push(line); line = ""; }
            const cs = [...word];
            let n = 1;
            while (n < cs.length && fits(cs.slice(0, n + 1).join(""))) n++;
            out.push(cs.slice(0, n).join(""));
            word = cs.slice(n).join("");
          }
          const next = line ? line + " " + word : word;
          if (fits(next) || !line) line = next;
          else { out.push(line); line = word; }
        }
        out.push(line);
      }
      return out;
    }
    const lineGap = (s) => s * 1.25;
    const pickerOptions = (v) => (Array.isArray(v.a.options) ? v.a.options.map(txt) : []);
    function content(v) {
      if (v.name === "Text") {
        const s = textSize(v), ls = lines(v);
        return [Math.max(...ls.map((l) => game.textWidth(l, s))), s + (ls.length - 1) * lineGap(s)];
      }
      if (v.name === "Button") return [game.textWidth(label(v), 16) + 32, 36];
      if (v.name === "Slider") return [160, 20];
      if (v.name === "Switch") return [44, 24];
      if (v.name === "Picker") { const size = num(v.a.size) ?? 16; return [Math.max(0, ...pickerOptions(v).map((o) => game.textWidth(o, size))) + 4 * size, size + 20]; }
      if (v.name === "TextField") return [160, 32];
      if (v.name === "Image") {
        const img = game._draw().picture(imageName(v));
        return img ? [img.naturalWidth, img.naturalHeight] : [0, 0];
      }
      return [0, 0];
    }
    const grows = (v) => v.name === "Spacer" && num(v.a.size) === null;
    // The size a view asks for: [w, h], padding included.
    function measure(v, inColumn) {
      const [pt, pr, pb, pl] = pad(v);
      let w, h;
      if (containers.has(v.name)) {
        const row = v.name === "Row" || (v.name === "ScrollView" && v.a.horizontal === true);
        const gap = num(v.a.spacing) ?? 0;
        let main = 0, cross = 0;
        v.children.forEach((c, i) => {
          const [cw, ch] = measure(c, !row);
          const [m, x] = row ? [cw, ch] : [ch, cw];
          main += (grows(c) ? 0 : m) + (i > 0 ? gap : 0);
          cross = Math.max(cross, x);
        });
        [w, h] = row ? [main, cross] : [cross, main];
      } else if (v.name === "Spacer") {
        const s = num(v.a.size);
        [w, h] = s === null ? [0, 0] : inColumn ? [0, s] : [s, 0];
      } else {
        [w, h] = content(v);
      }
      return [num(v.a.width) ?? w + pl + pr, num(v.a.height) ?? h + pt + pb];
    }
    function place(v, x, y, w, h, out) {
      out.push([v, x, y, w, h]);
      if (!containers.has(v.name)) return;
      const [pt, pr, pb, pl] = pad(v), row = v.name === "Row" || (v.name === "ScrollView" && v.a.horizontal === true), gap = num(v.a.spacing) ?? 0;
      const [ix, iy, iw, ih] = [x + pl, y + pt, w - pl - pr, h - pt - pb];
      const sizes = v.children.map((c) => measure(c, !row));
      const used = sizes.reduce((t, s, i) => t + (grows(v.children[i]) ? 0 : row ? s[0] : s[1]), 0) + gap * Math.max(0, v.children.length - 1);
      const growers = v.children.filter(grows).length;
      const left = (row ? iw : ih) - used;
      const share = growers ? Math.max(0, left) / growers : 0;
      const [from, more] = spread(v, growers ? Math.min(0, left) : left, v.children.length);
      const how = ["start", "center", "end", "stretch"].includes(v.a.align) ? v.a.align : row ? "center" : "stretch";
      const part = how === "center" ? 0.5 : how === "end" ? 1 : 0;
      let at = (row ? ix : iy) + from;
      v.children.forEach((c, i) => {
        const [cw, ch] = sizes[i];
        if (row) {
          const w2 = grows(c) ? share : cw;
          const h2 = how === "stretch" ? num(c.a.height) ?? ih : ch;
          place(c, at, iy + (ih - h2) * part, w2, h2, out);
          at += w2 + gap + more;
        } else {
          const h2 = grows(c) ? share : ch;
          const w2 = how === "stretch" ? num(c.a.width) ?? iw : cw;
          place(c, ix + (iw - w2) * part, at, w2, h2, out);
          at += h2 + gap + more;
        }
      });
    }
    function layout(view, x, y, w, h) {
      const [mw, mh] = measure(view, true);
      const out = [];
      place(view, x, y, w ?? mw, h ?? mh, out);
      return out;
    }
    const colour = (v) => (v === null || v === undefined ? null : v);
    // The theme's role when the app's theme has it, else the colour views have without one.
    const themed = (r, fallback) => (game._draw().role(r) ? r : fallback);
    const variantOf = (v) => (typeof v.a.variant === "string" && v.a.variant ? v.a.variant : "primary");
    const onRole = (r) => "on" + r[0].toUpperCase() + r.slice(1);
    // radius={8}, or each corner as CSS writes them ("14 0 0 14": top-left,
    // top-right, bottom-right, bottom-left).
    const cornersOf = (r) => {
      if (typeof r === "number") return [r, r, r, r];
      if (typeof r !== "string" || !r.trim()) return null;
      const n = r.trim().split(/\s+/).slice(0, 4).map((p) => Number(p.replace(/px$/, "")) || 0);
      return [n[0], n[1] ?? n[0], n[2] ?? n[0], n[3] ?? n[1] ?? n[0]];
    };
    const themeRadius = (v) => cornersOf(v.a.radius) ?? cornersOf(num(game._draw().themeValue("radius"))) ?? [0, 0, 0, 0];
    // The control being dragged (a Slider) and the TextField typed into, by
    // component and place in the walk.
    let grabbed = null, focused = null;
    // The focused TextField's caret and the other end of its selection
    // (letters from the start), and the first letter it shows.
    let caret = [0, 0, 0];
    // One edit of a field's letters at the caret (as damn-rt's
    // game_ui::edit): gives [letters, caret, anchor, copied, enter].
    const edit = (chars, c, a, ch) => {
      const len = chars.length;
      c = Math.min(c, len); a = Math.min(a, len);
      const lo = Math.min(c, a), hi = Math.max(c, a), code = ch.codePointAt(0);
      const cut = () => [chars.slice(0, lo).concat(chars.slice(hi)), lo, lo];
      const sp = (x) => /\s/.test(x);
      const wordLeft = (i) => { while (i > 0 && sp(chars[i - 1])) i--; while (i > 0 && !sp(chars[i - 1])) i--; return i; };
      const wordRight = (i) => { while (i < len && sp(chars[i])) i++; while (i < len && !sp(chars[i])) i++; return i; };
      if (ch === "\b") {
        if (lo < hi) return [...cut(), null, false];
        if (c > 0) return [chars.slice(0, c - 1).concat(chars.slice(c)), c - 1, c - 1, null, false];
        return [chars, c, a, null, false];
      }
      if (ch === "\n") return [chars, c, a, null, true];
      if (code === 0xE004) {
        if (lo < hi) return [...cut(), null, false];
        return [c < len ? chars.slice(0, c).concat(chars.slice(c + 1)) : chars, c, c, null, false];
      }
      if (code === 0xE020) return [chars, len, 0, null, false];
      if (code === 0xE021) return [chars, c, a, lo < hi ? chars.slice(lo, hi).join("") : null, false];
      if (code === 0xE022) return lo < hi ? [...cut(), chars.slice(lo, hi).join(""), false] : [chars, c, a, null, false];
      if ((code >= 0xE000 && code <= 0xE006) || (code >= 0xE010 && code <= 0xE016)) {
        const shift = code >= 0xE010, k = code - (shift ? 0x10 : 0);
        const to = k === 0xE000 && !shift && lo < hi ? lo : k === 0xE001 && !shift && lo < hi ? hi
          : k === 0xE000 ? Math.max(0, c - 1) : k === 0xE001 ? Math.min(len, c + 1) : k === 0xE002 ? 0 : k === 0xE003 ? len
          : k === 0xE005 ? wordLeft(c) : k === 0xE006 ? wordRight(c) : c;
        return [chars, to, shift ? a : to, null, false];
      }
      if (code >= 0xE000 && code <= 0xF8FF) return [chars, c, a, null, false];
      const [rest, at] = lo < hi ? [chars.slice(0, lo).concat(chars.slice(hi)), lo] : [chars, c];
      return [rest.slice(0, at).concat([ch], rest.slice(at)), at + 1, at + 1, null, false];
    };
    const fieldRoom = (w) => w - 16 - game.textWidth("M", 16) + 16 * 0.6e-6;
    const widthOf = (chars, a, b) => game.textWidth(chars.slice(a, b).join(""), 16);
    // The first letter shown with nothing chosen yet: as much before the caret as fits.
    const fieldFrom = (chars, c, w) => { let f = Math.min(c, chars.length); while (f > 0 && widthOf(chars, f - 1, c) <= fieldRoom(w)) f--; return f; };
    // Once the caret moved: it stays in sight, and the field shows as much as it can.
    const scrolled = (chars, c, f, w) => {
      f = Math.min(f, chars.length, c);
      while (f > 0 && widthOf(chars, f - 1, chars.length) <= fieldRoom(w)) f--;
      while (f < c && widthOf(chars, f, c) > fieldRoom(w)) f++;
      return f;
    };
    // The caret's place nearest x, for letters shown from `from` at `left`.
    const indexAt = (chars, from, left, x) => {
      let best = from, gap = Infinity;
      for (let i = from; i <= chars.length; i++) {
        const at = left + widthOf(chars, from, i);
        if (Math.abs(at - x) < gap) { gap = Math.abs(at - x); best = i; }
        if (at > x) break;
      }
      return best;
    };
    const controls = new Set(["Slider", "Switch", "TextField", "Picker"]);
    function ui(name, x, y, w, h, props) {
      const view = render(name, props && typeof props === "object" ? props : {});
      if (!view) return null;
      const d = game._draw();
      const [mx, my, pressed, held] = d.mouse();
      if (!held) grabbed = null;
      let clicked = null, used = false, focusHere = false;
      const calls = [];
      const typed = focused && focused.startsWith(name + "#") ? d.typed() : "";
      layout(view, x ?? 0, y ?? 0, w > 0 ? w : null, h > 0 ? h : null).forEach(([v, bx, by, bw, bh], i) => {
        const id = name + "#" + i, on = v.a.enabled !== false;
        const answers = typeof v.on.onClick === "function" && on;
        const over = mx >= bx && mx < bx + bw && my >= by && my < by + bh;
        if (answers && over) clicked = v.on.onClick;
        // The pointer over what answers (the innermost wins); a text cursor over a text field.
        if (on && over) {
          const want = v.name === "TextField" ? "text" : v.name === "Slider" || v.name === "Switch" || v.name === "Checkbox" || v.name === "Picker" || answers ? "pointer" : "";
          if (want) d.wantCursor(want);
        }
        if (controls.has(v.name) && on && pressed && over) {
          used = true;
          if (v.name === "Slider") grabbed = id;
          if (v.name === "Switch" && typeof v.on.onChange === "function") calls.push([v.on.onChange, v.a.on !== true]);
          if (v.name === "TextField") {
            const before = focused === id;
            focused = id; grabbed = id; focusHere = true;
            // The caret goes where it's pressed (Shift: the selection grows to there).
            const chars = [...(v.a.value === null || v.a.value === undefined ? "" : txt(v.a.value))];
            if (!before) caret = [chars.length, chars.length, fieldFrom(chars, chars.length, bw)];
            const at = indexAt(chars, Math.min(caret[2], chars.length), bx + 8, mx);
            caret = [at, before && d.shift() ? caret[1] : at, caret[2]];
          }
          // A Picker in a game steps through its options: its left half back, its right half on.
          if (v.name === "Picker" && typeof v.on.onChange === "function") {
            const opts = pickerOptions(v);
            if (opts.length) {
              const at = opts.indexOf(txt(v.a.value ?? ""));
              const next = mx < bx + bw / 2 ? (at <= 0 ? opts.length - 1 : at - 1) : (at + 1) % opts.length;
              calls.push([v.on.onChange, opts[next]]);
            }
          }
        }
        if (v.name === "Picker") {
          const fg = colour(v.a.color) ?? themed("text", "#e8e6f0");
          game.rect(bx, by, bw, bh, colour(v.a.background) ?? themed("surface", "#1f2230"));
          const size = num(v.a.size) ?? 16;
          game.text("\u2039", bx + 10, by + 8, size, fg);
          game.text("\u203a", bx + bw - 10 - size / 2, by + 8, size, fg);
          const shown = v.a.value == null ? "" : txt(v.a.value);
          game.text(shown, bx + (bw - game.textWidth(shown, size)) / 2, by + 8, size, fg);
          return;
        }
        if (v.name === "Slider") {
          const lo = num(v.a.min) ?? 0, hi = num(v.a.max) ?? 1, val = Math.min(hi, Math.max(lo, num(v.a.value) ?? lo));
          if (grabbed === id && typeof v.on.onChange === "function") {
            const raw = lo + ((mx - bx - 8) / Math.max(1, bw - 16)) * (hi - lo), st = num(v.a.step);
            const snapped = st > 0 ? Math.round((lo + Math.round((raw - lo) / st) * st) * 1e9) / 1e9 : raw;
            const next = Math.min(hi, Math.max(lo, snapped));
            if (next !== val) calls.push([v.on.onChange, next]);
          }
          const at = bx + 8 + (hi > lo ? (val - lo) / (hi - lo) : 0) * (bw - 16), cy = by + bh / 2;
          game.rect(bx + 8, cy - 2, bw - 16, 4, "#4b5563");
          game.rect(bx + 8, cy - 2, at - bx - 8, 4, colour(v.a.color) ?? themed("primary", "#3b82f6"));
          game.circle(at, cy, 8, grabbed === id ? "#bfdbfe" : "#ffffff");
          return;
        }
        if (v.name === "Switch") {
          const lit = v.a.on === true;
          game.rect(bx, by, bw, bh, lit ? colour(v.a.color) ?? themed("primary", "#3b82f6") : "#4b5563");
          game.circle(lit ? bx + bw - bh / 2 : bx + bh / 2, by + bh / 2, bh / 2 - 3, "#ffffff");
          return;
        }
        if (v.name === "TextField") {
          if (on) d.field(bx, by, bw, bh);
          const old = v.a.value === null || v.a.value === undefined ? "" : txt(v.a.value);
          let chars = [...old], [c, a, from] = caret;
          if (focused === id) {
            // Dragged across: the selection follows the pointer.
            if (held && !pressed && grabbed === id) c = indexAt(chars, Math.min(from, chars.length), bx + 8, mx);
            if (typed && on) {
              for (const ch of typed) {
                let copied, enter;
                [chars, c, a, copied, enter] = edit(chars, c, a, ch);
                if (copied !== null) clipboard.copy(copied);
                if (enter && typeof v.on.onSubmit === "function") calls.push([v.on.onSubmit, chars.join("")]);
              }
              if (typeof v.on.onChange === "function" && chars.join("") !== old) calls.push([v.on.onChange, chars.join("")]);
            }
            c = Math.min(c, chars.length); a = Math.min(a, chars.length);
            from = scrolled(chars, c, from, bw);
            caret = [c, a, from];
          }
          game.rect(bx, by, bw, bh, colour(v.a.background) ?? themed("surface", "#1f2230"));
          game.rect(bx, by + bh - 2, bw, 2, focused === id ? themed("primary", "#3b82f6") : themed("border", "#4b5563"));
          // What fits: from the first letter shown (the end of the text
          // when it isn't being typed into), up to the box's edge.
          const first = focused === id ? from : fieldFrom(chars, chars.length, bw);
          let to = first;
          while (to < chars.length && widthOf(chars, first, to + 1) <= bw - 16 + 16 * 0.6e-6) to++;
          const shown = chars.slice(first, to).join("");
          const xOf = (i) => bx + 8 + widthOf(chars, first, Math.min(to, Math.max(first, i)));
          if (focused === id && c !== a) {
            const x0 = xOf(Math.min(c, a)), x1 = xOf(Math.max(c, a));
            game.rect(x0, by + 6, x1 - x0, 20, d.role("primary") ? "primary/40" : "#3b82f666");
          }
          if (shown) game.text(shown, bx + 8, by + 8, 16, colour(v.a.color) ?? themed("text", "#e8e6f0"));
          else if (v.a.placeholder !== undefined && v.a.placeholder !== null) {
            const all = [...txt(v.a.placeholder)];
            let n = 0;
            while (n < all.length && game.textWidth(all.slice(0, n + 1).join(""), 16) <= bw - 16 + 16 * 0.6e-6) n++;
            game.text(all.slice(0, n).join(""), bx + 8, by + 8, 16, "#6b7280");
          }
          if (focused === id) game.rect(xOf(c), by + 7, 2, 18, "#e8e6f0");
          return;
        }
        let bg = colour(v.a.background) ??
          (v.name === "Card" ? themed("surface", "#24273a") : v.name === "Button" ? (v.a.enabled === false ? "#4b5563" : themed(variantOf(v), "#3b82f6")) : null);
        // Anything that answers a click lightens under the pointer and darkens while pressed, whatever its colour.
        if (bg && answers && over) bg = d.shade(bg, held ? -0.12 : 0.18);
        // Rounded corners, a shadow under it, a line around it.
        const c2 = d.ctx, radius = (v.name === "Card" || v.name === "Button" ? themeRadius(v) : cornersOf(v.a.radius) ?? [0, 0, 0, 0]).map((k) => Math.max(0, Math.min(k, bw / 2, bh / 2)));
        const lift = Math.min(4, Math.max(0, num(v.a.shadow) ?? 0));
        const shape = (x, y, w, h, r) => { c2.beginPath(); if (c2.roundRect) c2.roundRect(x, y, w, h, r.map((k) => Math.max(0, k))); else c2.rect(x, y, w, h); };
        // Written as text: a soft edge from layers, each a little smaller than
        // the last, that together reach its colour (as damn-rt draws it).
        if (c2 && typeof v.a.shadow === "string") for (const [sx, sy, blur, more, tint] of shadowsOf(v.a.shadow).reverse()) {
          let hex = d.col(tint).slice(1);
          if (hex.length < 6) hex = [...hex].map((k) => k + k).join("");
          const alpha = Math.min(0.999, hex.length === 8 ? parseInt(hex.slice(6), 16) / 255 : 1);
          const n = blur > 0 ? Math.min(12, Math.max(2, Math.ceil(blur / 2))) : 1;
          const rgb = [0, 2, 4].map((k) => parseInt(hex.slice(k, k + 2), 16)).join(",");
          c2.fillStyle = `rgba(${rgb},${1 - (1 - alpha) ** (1 / n)})`;
          for (let i = 0; i < n; i++) {
            const grow = more + blur * 0.6 * (1 - (2 * i + 1) / n), w = bw + grow * 2, h = bh + grow * 2;
            if (w > 0 && h > 0) { shape(bx + sx - grow, by + sy - grow, w, h, radius.map((k) => Math.max(0, Math.min(k + grow, w / 2, h / 2)))); c2.fill(); }
          }
        }
        if (c2 && lift > 0) { shape(bx, by + lift, bw, bh, radius); c2.fillStyle = `rgba(0,0,0,${0.08 + lift * 0.03})`; c2.fill(); }
        if (bg && c2) { shape(bx, by, bw, bh, radius); c2.fillStyle = d.col(bg); c2.fill(); }
        const line = typeof v.a.border === "string" ? v.a.border.trim().split(/\s+/) : null;
        if (c2 && line && line[0]) {
          const lw = Number(line[0]), lc = Number.isFinite(lw) ? (line[1] || "#000") : line[0], w2 = Number.isFinite(lw) ? lw : 1;
          shape(bx + w2 / 2, by + w2 / 2, bw - w2, bh - w2, radius.map((k) => k - w2 / 2));
          c2.strokeStyle = d.col(lc); c2.lineWidth = w2; c2.stroke();
        }
        const [pt, pr, pb, pl] = pad(v);
        // align="center" (or "end"): each line in the room its box has.
        const part = v.a.align === "center" ? 0.5 : v.a.align === "end" || v.a.align === "right" ? 1 : 0;
        if (v.name === "Text") lines(v).forEach((l, k) => game.text(l, bx + pl + (part ? (bw - pl - pr - game.textWidth(l, textSize(v))) * part : 0), by + pt + k * lineGap(textSize(v)), textSize(v), colour(v.a.color) ?? themed("text", "#e8e6f0")));
        if (v.name === "Button") {
          const t = label(v);
          game.text(t, bx + (bw - game.textWidth(t, 16)) / 2, by + (bh - 16) / 2, 16, colour(v.a.color) ?? themed(onRole(variantOf(v)), "#ffffff"));
        }
        if (v.name === "Image") {
          const name = imageName(v), img = game._draw().picture(name), w = bw - pl - pr, h = bh - pt - pb;
          if (img && v.a.fit !== "fill" && w > 0 && h > 0) {
            // All of it seen in the middle of its box, or the box covered by its middle.
            const iw = img.naturalWidth, ih = img.naturalHeight;
            if (v.a.fit === "cover") { const k = Math.max(w / iw, h / ih); game.sprite(name, (iw - w / k) / 2, (ih - h / k) / 2, w / k, h / k, bx + pl, by + pt, w, h); }
            else { const k = Math.min(w / iw, h / ih); game.image(name, bx + pl + (w - iw * k) / 2, by + pt + (h - ih * k) / 2, iw * k, ih * k); }
          } else game.image(name, bx + pl, by + pt, w, h);
        }
      });
      // A press outside this component's TextField takes the typing away from it.
      if (pressed && !focusHere && focused && focused.startsWith(name + "#")) focused = null;
      if (focused !== null) d.typing(true);
      for (const [f, value] of calls) f(value);
      if (pressed && clicked && !used) {
        clicked(null);
        used = true;
      }
      if (used) d.used();
      return null;
    }
    const round = (n) => Math.round(n * 1000) / 1000;
    function layoutOf(name, w, h, props) {
      const view = render(name, props && typeof props === "object" ? props : {});
      if (!view) return [];
      return layout(view, 0, 0, w > 0 ? w : null, h > 0 ? h : null).map(([v, x, y, bw, bh]) => ({ view: v.name, x: round(x), y: round(y), w: round(bw), h: round(bh) }));
    }
    return { ui, layoutOf, component };
  })();

  // Views as data, for components a game draws (`game.ui`).
  // The window's size in CSS pixels (0 without one: a program on Node), and
  // its kind: "phone" under 600 wide, "tablet" under 1024, else "desktop".
  // The layout viewport (the device's width with width=device-width), not
  // innerWidth: on a phone that grows when the page is wider than the screen.
  const screenW = () => (typeof window !== "undefined" && ((document.documentElement && document.documentElement.clientWidth) || window.innerWidth)) || 0;
  const screenH = () => (typeof window !== "undefined" && ((document.documentElement && document.documentElement.clientHeight) || window.innerHeight)) || 0;
  // What the notch, camera, home bar and corners cover: CSS's
  // env(safe-area-inset-*), read off a hidden element padded by it.
  let safeProbe = null;
  const safeArea = () => {
    const none = { top: 0, bottom: 0, left: 0, right: 0 };
    if (typeof document === "undefined" || !document.body) return none;
    if (!safeProbe) {
      safeProbe = document.createElement("div");
      safeProbe.style.cssText = "position:fixed;visibility:hidden;pointer-events:none;top:0;left:0;" +
        "padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)";
      document.body.appendChild(safeProbe);
    }
    const s = getComputedStyle(safeProbe), n = (v) => parseFloat(v) || 0;
    return { top: n(s.paddingTop), bottom: n(s.paddingBottom), left: n(s.paddingLeft), right: n(s.paddingRight) };
  };
  // The on-screen keyboard: how much of the window the visual viewport lost.
  const keyboardHeight = () => {
    const v = typeof window !== "undefined" && window.visualViewport;
    return v ? Math.max(0, Math.round(screenH() - v.height - v.offsetTop)) : 0;
  };
  // A foldable: the Device Posture API says folded or not, the Viewport
  // Segments API where the panels are. Browsers don't give the angle.
  // Specs: the fold to give instead of the device's (nil: the device's own).
  let foldSim = null;
  let stillSim = null;
  const simulateFold = (f) => {
    if (typeof f === "string") f = { state: f };
    if (f === null || f === undefined) foldSim = null;
    else if (typeof f !== "object" || Array.isArray(f)) panic('screen.simulateFold takes a state ("flat", "half", "closed", "none"), a record with it, or nil');
    else {
      if (!["flat", "half", "closed", "none"].includes(f.state)) panic('screen.simulateFold: a fold is "flat", "half", "closed" or "none", not ' + show(f.state ?? null));
      const n = (v) => (typeof v === "number" ? v : 0);
      const hinges = Array.isArray(f.hinges) ? f.hinges.map((h) => ({ x: n(h.x), y: n(h.y), w: n(h.w), h: n(h.h) })) : [];
      // Opened, it shows its two panels, unless told how many.
      const open = f.state === "flat" || f.state === "half";
      const panels = f.panels > 0 ? f.panels : Array.isArray(f.hinges) ? hinges.length + 1 : open ? 2 : 1;
      foldSim = { state: f.state, angle: typeof f.angle === "number" ? f.angle : null, panels, hinges };
    }
    if (uiRedraw) uiRedraw();
    return null;
  };
  const fold = () => {
    if (foldSim) return { ...foldSim, hinges: foldSim.hinges.map((h) => ({ ...h })) };
    const posture = typeof navigator !== "undefined" && navigator.devicePosture ? navigator.devicePosture.type : null;
    const segs = typeof window !== "undefined" && window.viewport && window.viewport.segments ? [...window.viewport.segments] : [];
    if (segs.length <= 1 && posture !== "folded") return { state: "none", angle: null, panels: 1, hinges: [] };
    const hinges = [];
    for (let i = 1; i < segs.length; i++) {
      const a = segs[i - 1], b = segs[i];
      hinges.push(b.left >= a.right
        ? { x: a.right, y: a.top, w: b.left - a.right, h: a.height }
        : { x: a.left, y: a.bottom, w: a.width, h: b.top - a.bottom });
    }
    return { state: posture === "folded" ? "half" : "flat", angle: null, panels: Math.max(1, segs.length), hinges };
  };
  // Specs: true makes openWindow open nothing and say it did, false makes it
  // act as where one window shows (it goes there in this one).
  let windowsSim = null;
  // screen.hidden(): the page is in a background tab or a minimized window.
  // Watched from the first time the program asks, so the views that show it
  // draw again, and what waits for it (screen.onShow) runs.
  let hiddenSim = null, watching = false;
  const onShows = new Set();
  const shown = () => { for (const f of [...onShows]) timerRun(f); };
  const watchHidden = () => {
    if (watching || typeof document === "undefined" || !document.addEventListener) return;
    watching = true;
    document.addEventListener("visibilitychange", () => { if (!document.hidden) shown(); if (uiRedraw) uiRedraw(); });
  };
  const screen = {
    // Another window of the app at `path` (RFC 0004): a popup of the given
    // size, or a new tab. Where none opens (blocked, or no browser), it goes
    // to `path` in this one and gives false.
    openWindow: (path, opts) => {
      const p = String(path).startsWith("/") ? String(path) : "/" + path;
      const here = () => { nav.go(p); return false; };
      if (windowsSim !== null) return windowsSim ? true : here();
      if (!navPage || typeof window.open !== "function") return here();
      const o = opts && typeof opts === "object" ? opts : {};
      const features = [];
      if (typeof o.width === "number") features.push("width=" + Math.round(o.width));
      if (typeof o.height === "number") features.push("height=" + Math.round(o.height));
      if (features.length) features.unshift("popup");
      const address = location.origin + (navPaths ? navBase + urlSafe(p) : location.pathname + "#" + urlSafe(p));
      const w = window.open(address, "_blank", features.join(","));
      if (!w) return here();
      try { w.opener = null; } catch (_) {}
      return true;
    },
    windows: () => tabs.count(),
    // A window the app opened can close itself; the browser keeps the others.
    closeWindow: () => {
      if (!navPage || typeof window.close !== "function") return false;
      window.close();
      return true;
    },
    hidden: () => { watchHidden(); return hiddenSim ?? (typeof document !== "undefined" && document.hidden === true); },
    // f runs each time the app is shown again; what it gives stops that.
    onShow: (f) => { const each = () => f(); watchHidden(); onShows.add(each); return () => { onShows.delete(each); return null; }; },
    // Specs: as if the app was hidden, or shown again.
    simulateHidden: (on) => { const was = hiddenSim === true; hiddenSim = on === true; if (was && !hiddenSim) shown(); return null; },
    simulateWindows: (on) => { windowsSim = on === true; return null; },
    // The page as the user sees it, as a PNG: f gets its bytes (nil if the
    // browser won't draw it). Drawn from the page's own elements, so the
    // dev tools aren't in it; a web font it can't reach draws in a fallback.
    capture: (f) => {
      screenShot().then((bytes) => f(bytes), (e) => { writeErr("the screen could not be captured: " + (e && e.message ? e.message : String(e)) + "\n"); f(null); }).finally(resumed);
      return null;
    },
    // A screen, window or tab the user picks in the browser's dialog, as a
    // PNG of one frame (nil if they cancel). Call it from a click.
    captureDisplay: (f) => {
      displayShot().then((bytes) => f(bytes), (e) => { if (!(e && e.name === "NotAllowedError")) writeErr("the display could not be captured: " + (e && e.message ? e.message : String(e)) + "\n"); f(null); }).finally(resumed);
      return null;
    },
    // The browser's print dialog, for what the page shows (printed={false}
    // and printOnly={true} choose what goes on paper).
    print: () => {
      if (typeof window === "undefined" || typeof window.print !== "function") return false;
      window.print();
      return true;
    },
    width: () => screenW(),
    height: () => screenH(),
    size: () => { const w = screenW(); return w <= 0 ? "none" : w < 600 ? "phone" : w < 1024 ? "tablet" : "desktop"; },
    orientation: () => { const w = screenW(), h = screenH(); return w <= 0 ? "none" : w > h ? "landscape" : "portrait"; },
    safeArea, keyboardHeight, fold, simulateFold,
    // The user asked the system for less motion (false on Node).
    reducedMotion: () => stillSim ?? (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches),
    simulateReducedMotion: (on) => { stillSim = on === true; return null; },
    // An installed web app (added to the home screen, or installed from the
    // browser) rather than a page in a tab. Off the web, a program is an app.
    installed: () => {
      if (typeof window === "undefined" || typeof document === "undefined") return true;
      if (navigator.standalone === true) return true;
      const m = (q) => window.matchMedia && window.matchMedia("(display-mode: " + q + ")").matches;
      return m("standalone") || m("fullscreen") || m("minimal-ui") || m("window-controls-overlay");
    },
    flat: (xs) => [...iter(xs)].flatMap((x) => (Array.isArray(x) ? x : x === null || x === undefined ? [] : [x])),
    each: (xs, f) => [...iter(xs)].flatMap((x) => { const r = f(x); return Array.isArray(r) ? r : [r]; }),
  };

  const seal = (v) => { if (v !== null && typeof v === "object") Object.freeze(v); return v; };

  return {
    hooks,
    Panic, Propagate, print, show, write, iadd, isub, imul, idiv, imod, div, mod, add, eq, is, typeName,
    length, at, ati, setAt, setAti, member, range, iter, iterCopy, enumerate, destruct, method, ok, err, isOk, isErr, propagate,
    toThrow, caught, isPanic, checkFailed, noMatch, panic, expect, todo, question, runSpecs, sleep, sleepAsync, resumed, httpAsync,
    benchStart, benchEnd, schedule, enumWritten, toInt, toFloat, str, runMain, keep, restoreKept, globals, seal, spawn, tasks, asTask,
    floor: Math.floor, ceil: Math.ceil, round: Math.round,
    sum: (...xs) => (xs.length === 1 && Array.isArray(xs[0]) ? xs[0] : xs).reduce((a, b) => a + b, 0),
    assert: (c, m) => { if (c !== true) panic("assertion failed" + (m ? ": " + m : "")); return null; },
    console: console_, process: processMod, fs, string, regex, datetime, math, json, js: jsm, set, dict, env, exception, unique, jsobject, jsreflect, auth, screen, storage, share, clipboard, files, filesOfList,
    transport, http, server, gpio, wifi, i2c, mqtt, tcp, serial, crypto: cryptoMod, tabs, app, glyphs, workerFetch, workerScheduled, running, durableCall, durableMake, durableClass, sqlite, timer, pagesocket, pagekey, apphost, nav, setRedraw, assetUrl, spi, bits, worker, webworker: worker, game, parent,
    langchain: notYet("langchain"), langgraph: notYet("langgraph"),
  };
})();
// ==== end of Damn runtime ====
