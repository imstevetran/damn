'use strict'
// An object with a getter and a setter, its functions set after it's made.
var formats = require('./formats')
var has = Object.prototype.hasOwnProperty
var toISO = Date.prototype.toISOString
var regExpTest = RegExp.prototype.test
var arrayJoin = Array.prototype.join
var push = Array.prototype.push
var fromCharCode = String.fromCharCode
var store = { size: 3 }

var box = {
  name: 'box',
  get size () { return store.size },
  set size (n) { store.size = n * 2 },
  grow: undefined
}
box.grow = function grow (by) {
  box.size = box.size + by
  return box.size
}
box.format = function (v, how) {
  return formats.formatters[how || formats['default']](v)
}
box.known = function (k) { return has.call(Object.prototype, k) }
box.bare = function (k, v) {
  var o = { __proto__: null }
  o[k] = v
  return Object.keys(o)
}
box.date = function (ms) { return toISO.call(new Date(ms)) }
box.test = function (s) { return regExpTest.call(/^a+$/, s) }
box.joins = function (v) { return v !== null && typeof v === 'object' && v.join === arrayJoin }
box.add = function (list, more) { push.apply(list, more); return list }
box.pair = function (a, b) { return fromCharCode(a, b) }
box.holes = function () { var a = []; a[2] = 'x'; a[0] = 'y'; return [has.call(a, 1), has.call(a, 2), Object.keys(a).join()] }
box.at = function (s) { var m = s.match(/\d+/); return m ? m.index + ':' + m[0] : 'none' }
box.sign = function (n) { switch (n) { case -1: return 'less'; case 0: return 'same'; default: return 'more' } }
box.bytes = function () { var a = new Uint8Array(5); a.set([1, 2], 2); return Array.from(a) }
module.exports = box
