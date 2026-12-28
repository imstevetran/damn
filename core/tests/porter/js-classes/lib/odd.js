'use strict'

module.exports = isOdd
const isEven = require('./even')

function isOdd (n) {
  return n === 0 ? false : isEven(n - 1)
}
