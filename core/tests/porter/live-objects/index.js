'use strict'
const WORDS = require('./words')

// Classes handed on with their statics.
class Square { static sides = 4; static is(n) { return n === Square.sides } constructor(s) { this.s = s } area() { return this.s * this.s } }
class Line { static sides = 1; static is(n) { return n === 1 } constructor(s) { this.s = s } area() { return 0 } }
const registered = []
function register(...args) { registered.push(...args) }
register(Square, Line)
function shapeOf(n, s) { for (const C of registered) { if (C.is(n)) return new C(s).area() + C.sides } return -1 }

// What a prototype gets after the class was made.
function Point(x) { this.x = x }
Point.prototype.valueOf = function () { return this.x }
Point.prototype.toString = function () { return 'P' + this.x }
;['left', 'right'].forEach(function (k, i) { Point.prototype[k] = function (n) { return new Point(this.x + (i ? n : -n)) } })
function points() { const a = new Point(5), b = new Point(7); return [b - a, a < b, a.left(2).x, a.right(2).x, String(a), a + 1, `${b}`, +a] }

// Functions that hold fields.
function counter(step = 1) { const f = function () { f.count += step; return f.count }; f.count = 0; f.label = 'n' + step; return f }
function counted() { const a = counter(), b = counter(5); a(); a(); b(); return [a.count, b.count, b.label, a === a, a === b] }

// The same thing, and things that look the same.
function same(a, b) { return [a === b, a === a, [1] === [1], a == b] }
function without(list, x) { return list.filter((y) => y !== x).length }

// Defaults that read the ones before them.
function range(from, to = from + 2, step = to > from ? 1 : -1) { const out = []; for (let i = from; step > 0 ? i < to : i > to; i += step) out.push(i); return out }

// Text and list methods of a value whose kind isn't known.
function texts(v) { return [v.trim(), v.toUpperCase(), v.normalize('NFD').length, v.startsWith(' '), v.endsWith('x')] }
function lists(v) { return [[...v.entries()], [...v.keys()], v.with(0, 9), v.toSorted((a, b) => b - a), v.toSpliced(1, 1), v] }
function symbols() { const s = Symbol('a'); return [typeof s, s === s, Symbol('a') === s] }
function copies() { const a = { n: { m: [1] } }; const b = structuredClone(a); b.n.m.push(2); return [a, b] }

module.exports = { WORDS, shapeOf, points, counted, same, without, range, texts, lists, symbols, copies }
