'use strict'
var replace = String.prototype.replace
module.exports = {
  'default': 'B',
  formatters: { A: function (v) { return replace.call(v, /%20/g, '+') }, B: function (v) { return String(v) } },
  A: 'A',
  B: 'B'
}
