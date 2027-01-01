'use strict'
const errors = require('./errors')
const one = require('./one')
const shapes = require('./shapes')
const box = require('./record')
const calls = require('./calls')
const wrapped = require('./wrapped')
const env = process.env || {}
const K = { A: 'alpha', B: 'beta' }
function dec(s) { try { return [decodeURIComponent(s), decodeURI(s)] } catch (e) { return [e.name, e.message, e instanceof URIError] } }
function decs(xs) { return xs.map(decodeURIComponent) }
function text(v) { return [JSON.stringify(v, null, 2), JSON.stringify(v, null, '--'), JSON.stringify(v, ['a', 'b']), JSON.stringify(v, (k, x) => typeof x === 'number' ? x + 1 : x), JSON.stringify(v, null, 20)] }
function is() { return [Object.is(NaN, NaN), Object.is(0, -0), Object.is('a', 'a'), Number.isSafeInteger(9007199254740992), Number.isSafeInteger(5), Number.isSafeInteger(1.5), [1, 2, 3].every(Number.isSafeInteger)] }
function keys(n) { return { z: 1, [K.A]: n, ['k' + n]: [n], b: 2, [K.B](x) { return x }, ...{ z: 3 } } }
function add3(a, b, c) { return [a, b, c] }
function spread(xs) { return [add3(...xs), [].concat(...xs), [0].concat(...[[1], [2]]), Math.max(...[3, 9]), add3(1, ...xs)] }
function b64(s) { const e = btoa(s); let bad; try { bad = atob('a') } catch (x) { bad = x.message } return [e, atob(e) === s, atob('YQ'), bad] }
function swap(a, b) { [a, b] = [b, a]; const o = {}; let n; ({ n, m: o.deep, z: o.z = 5 } = { n: 1, m: [2] }); return [a, b, n, o] }
function order() { let v; const o = [(v = 1) + 0, v, (v = 2) + 0, v]; let w = 0; const q = [w++, w, w++, w]; let z = 5; return [o, q, z + (z = 1), [z, (z = 9), z], Uint8Array.of(300, (v = 7) & 3, v)] }
function vals() { return [[1, [2], 'a'].filter(Array.isArray), [1.5, 2.5].map(Math.floor), ['{"a":1}'].map(JSON.parse)] }
function order2(xs) {
  const st = { pos: 0, get(k) { return k } }
  const a = xs[st.pos++] * 100 + xs[st.pos++] * 10 + xs[st.pos++]
  let i = 0; const out = []; out[i++] = i; out[i] = i++; let j = 3; j = j++ + 1
  let c; let n = 0; while ((c = xs[n++]) && n < 3) out.push(c, n)
  let k = 1, m = k++, q = k; const t = k++ > 1 ? k : -k; const u = (i = 5, i++) + i
  return [a, st.pos, out, i, j, n, m, q, t, k, u]
}
const slug = (s) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
module.exports = {
  count: calls.count, total: calls.total, tail: calls.tail, passing: calls.passing, rest: calls.rest, curry: calls.curry, named: calls.named, cased: calls.cased, keep: calls.keep, tally: calls.tally, sizes: calls.sizes,
  order2, order, vals, b64, swap, dec, decs, text, is, keys, spread, slug,
  coded: errors.coded, kinds: errors.kinds, fail: errors.fail, seq: errors.seq, put: errors.put, isB: one.isB,
  quiet: () => !!env.EVERYDAY_NOT_SET, wrap: wrapped.wrap, listed: (xs) => new Date(xs).getMonth(),
  greet: shapes.greet, names: shapes.names, patterns: shapes.patterns, own: shapes.own, proto: shapes.proto,
  grow: box.grow, format: box.format, known: box.known, bare: box.bare, date: box.date, test: box.test, joins: box.joins, add: box.add, pair: box.pair, holes: box.holes, at: box.at, sign: box.sign, bytes: box.bytes,
}
