const arrayProto = Array.prototype
const objectProto = Object.prototype
const hasOwn = objectProto.hasOwnProperty
const slice = arrayProto.slice
function count() { return arguments.length }
function total(...xs) { return xs.reduce((a, b) => a + b, 0) }
function tail(first, ...rest) { return [first, rest.length, rest] }
// A function that takes any number, kept and called as a value.
const passing = (f) => function () { return f(arguments.length, slice.call(arguments, 1)) }
const rest = (f) => (...args) => f.apply(null, args)
// `length`: how many parameters a function names.
const curry = (f, ...kept) => kept.length >= f.length ? f(...kept) : (...more) => curry(f, ...kept, ...more)
const named = (o, name, ...args) => o[name](...args)
const cased = (s, name) => s.charAt(0)[name]() + s.slice(1)
class Kept { constructor() { this.all = [] } }
Kept.prototype['delete'] = function (x) { this.all = this.all.filter((y) => y !== x); return this.all.length }
function keep(...xs) { const k = new Kept(); k.all = xs; return [k['delete'](xs[0]), k.all] }
function tally(xs) { const out = {}; for (const x of xs) out[x] = hasOwn.call(out, x) ? out[x] + 1 : 1; return out }
const sizes = (v) => [Object.keys(v).length, hasOwn.call('hi', '1'), hasOwn.call('hi', '2')]
module.exports = { count, total, tail, passing, rest, curry, named, cased, keep, tally, sizes }
