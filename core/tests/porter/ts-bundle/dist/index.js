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
//# sourceMappingURL=index.js.map
