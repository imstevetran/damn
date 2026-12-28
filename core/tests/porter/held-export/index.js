'use strict'

const greet = require('./lib/greet')

module.exports = function welcome (names) {
  return names.map((n) => greet(n)).join(', ')
}
