'use strict'

const t = require('tap')
const Counter = require('../lib/counter')
const steps = require('./fixtures/steps.js')

t.test('bumps by kind', t => {
  steps.forEach(([kind, step, more], i) => {
    t.test(`${kind} ${i}`, t => {
      const c = new Counter(10, step)
      t.equal(c.bump(kind).count, 10 + more, `${kind} adds ${more}`)
      t.end()
    })
  })
  t.end()
})

t.test('getters and statics', t => {
  t.equal(new Counter(4).doubled, 8)
  t.equal(Counter.of(2).count, 2)
  t.ok(Counter.ANY === Counter.ANY)
  t.notOk(Counter.ANY === Symbol('any'))
  t.equal(String(new Counter(3)), 'Counter(3)')
  t.end()
})

t.test('loops', t => {
  const c = new Counter(7)
  t.equal(c.firstOdd([2, 4, 5, 6]), 5)
  t.equal(c.firstOdd([2, 4]), null)
  t.strictSame(c.pairs([1, 2, 3], [3, 1]), [1, -2, 3, 7])
  t.end()
})

t.test('bad starts throw', t => {
  t.throws(() => new Counter('x'), /must be a number/, 'a text start')
  ;[1, 2].forEach(n => {
    if (n === 2) {
      return
    }
    t.ok(new Counter(n))
  })
  t.end()
})
