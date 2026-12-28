'use strict'

// even.js and odd.js require each other.
module.exports = isEven
const isOdd = require('./odd')

function isEven (n) {
  return n === 0 ? true : isOdd(n - 1)
}
