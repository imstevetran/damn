"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.Counter = void 0;
exports.lastGt = lastGt;
exports.asked = asked;
exports.options = options;
function fromCode(code) { return String.fromCodePoint(code); }
function at(text, word, at) { return text.startsWith(word, at); }
const link = (href, title) => `<a href="${encodeURI(href)}"${title ? ` title="${title}"` : ''}>`;
exports.fromCode = fromCode;
exports.at = at;
exports.link = link;
class Counter {
    constructor() { this.counts = new Map(); this.seen = []; }
    #last;
    add(word) { this.counts.set(word, (this.counts.get(word) ?? 0) + 1); this.#last = word; this.seen.push(word); return this; }
    count(word) { return this.counts.get(word) ?? 0; }
    last() { return this.seen.slice(-1).pop()?.toUpperCase(); }
}
exports.Counter = Counter;
const cache = new WeakMap();
function lastGt(frame) { const found = frame ? frame.src.lastIndexOf('>') : -1; if (!frame) return found; frame.lastGt ??= found; const again = (frame.lastGt ??= 99); return again; }
function asked(key) { let n = cache.get(key) ?? 0; n += 1; cache.set(key, n); return n; }
function options(given) { const o = { ...given }; o.gfm ??= true; o.breaks ||= false; return o; }
const word = /[a-z]+/g;
function words(text) { const out = []; for (const m of text.matchAll(word)) { out.push(m[0] + '@' + m.index); } return out; }
function wordAfter(text, pos) { const all = text.includes(' ') ? text.matchAll(word) : undefined; let m = all?.next().value; while (m && m.index + m[0].length < pos) { m = all.next().value; } return m ? m[0] : undefined; }
function lines(text) { const out = []; let n = 0; for (let start = 0, end; (end = text.indexOf('\n', start)) >= 0; start = end + 1) { n++; out.push(n + ':' + text.slice(start, end)); } return out; }
function pick(text, budget, cost) { let cap; let spent = 'ok'; if ((cap = /^\d+/.exec(text)) || (cap = /^[a-z]+/.exec(text))) { spent = cap[0]; } if (budget && (budget.left -= cost) < 0) { spent += '!'; } let first, second; [first, second] = text.split('-'); return spent + '/' + first + '/' + (second ?? ''); }
let seen;
function remember(word) { (seen ??= new Set()).add(word); return seen.size; }
const handlers = { up: (x) => x.toUpperCase() };
function handle(kind, x) { if (Object.hasOwn(handlers, kind) && handlers[kind]) { return handlers[kind].call({ kind }, x); } return x; }
Object.assign(exports, { words, wordAfter, lines, pick, remember, handle });
//# sourceMappingURL=index.js.map
