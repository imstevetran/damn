'use strict'

class Bag {
  constructor (...items) {
    this.items = []
    this.add(...items)
  }

  add (...more) {
    more.forEach((m) => { this.items.push(m) })
    return this.items.length
  }

  label (prefix, ...rest) {
    return prefix + ':' + rest.join(',')
  }
}

function count (bag) {
  return bag.add(7, 8, 9)
}

module.exports = { Bag, count }
