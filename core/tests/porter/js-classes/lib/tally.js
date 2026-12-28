'use strict'

const Counter = require('./counter')

class Tally {
  constructor () {
    this.items = new Map()
  }

  bump (key) {
    this.items.set(key, (this.items.get(key) || 0) + 1)
    return this
  }

  get kinds () {
    return this.items.size
  }
}

// A Tally or a Counter: which `bump` is decided as it runs.
Tally.bumpAll = function (things) {
  for (const thing of things) {
    thing.bump('once')
  }
  return things.filter((thing) => thing instanceof Counter).length
}

module.exports = Tally
