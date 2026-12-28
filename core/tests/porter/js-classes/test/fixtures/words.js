'use strict'

const names = new Map([['a', 'apple'], ['b', 'banana']])

module.exports = []
for (const [key, fallback] of [['a', 'none'], ['z', 'none'], ['b', 'x']]) {
  module.exports.push([names, key, fallback])
}
