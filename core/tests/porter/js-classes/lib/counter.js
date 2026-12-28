'use strict'

const ANY = Symbol('any')

class Counter {
  count = 0

  constructor (start, step) {
    if (typeof start !== 'number') {
      throw new TypeError('start must be a number')
    }
    this.count = start
    this.step = step || 1
  }

  static get ANY () {
    return ANY
  }

  static of (n) {
    return new Counter(n)
  }

  get doubled () {
    return this.count * 2
  }

  bump (kind) {
    switch (kind) {
      case 'twice':
        this.count += this.step
        // falls through
      case 'once':
        this.count += this.step
        break
      default:
        this.count++
    }
    return this
  }

  firstOdd (xs) {
    let i = 0
    let found = null
    do {
      const x = xs[i]
      i += 1
      if (x % 2 === 0) {
        continue
      }
      found = x
      break
    } while (i < xs.length)
    return found
  }

  pairs (xs, ys) {
    const out = []
    outer: for (const x of xs) {
      for (const y of ys) {
        if (x === y) {
          out.push(x)
          continue outer
        }
      }
      out.push(-x)
    }
    return [...out, this.count]
  }

  toString () {
    return `Counter(${this.count})`
  }
}

module.exports = Counter
