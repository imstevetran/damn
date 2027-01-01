"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.default = void 0;
var _a = _interopRequireDefault(require("./util/a"));
var _proto = _interopRequireDefault(require("./proto"));
function _interopRequireDefault(e) { return e && e.__esModule ? e : { default: e }; }
function greet(name) {
  var options = arguments.length > 1 && arguments[1] !== undefined ? arguments[1] : {};
  var mark = arguments.length > 2 && arguments[2] !== undefined ? arguments[2] : '!';
  return (options.hi || 'hi') + ' ' + name + mark;
}
function names() { return ['x', 1, true, [], {}, new Map(), /a/, new Date(0)].map(function (x) { return x.constructor.name; }); }
function dots(m) { return '<' + m.length + '>'; }
function patterns(s) {
  return [/[\uD800-\uDBFF][\uDC00-\uDFFF]/.test(s), /\ud83d[\ude00-\ude4f]/.test(s), /[^\x00-\x1F\cX]/.test(s), /\</.test(s), /a{,2}/.test(s), /^[^a\ud800-\udfff]+$/.test(s), Number(s), s.replace(/\.+/g, dots)];
}
function own(key, value) { var o = {}; Object.defineProperty(o, key, { value: value, enumerable: true, configurable: true, writable: true }); return Object.keys(o); }
var shapes = { greet: greet, names: names, patterns: patterns, own: own, a: _a.default, proto: _proto.default };
var _default = exports.default = shapes;
module.exports = exports.default;
module.exports.default = exports.default;
