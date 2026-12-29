'use strict'

const { test } = require('tap')
const c = require('../index.cjs')

test('exports as TypeScript writes them', t => {
  t.equal(c.secondsInMinute, 60)
  t.equal(c.minutesInHour, 60)
  t.equal(c.durationSeconds({ hours: 1, minutes: 2, seconds: 3 }), 3723)
  t.equal(c.toSeconds({ minutes: 1 }), 60)
  t.equal(c.defaultUnit.name, 'minute')
  t.equal(c.defaultUnit.label(5), '5 min')
  t.end()
})

test('what compiled code calls', t => {
  t.equal(c.rounded(2.7), 2)
  t.equal(c.rounded(-0.4), 0)
  t.equal(c.rounded(2.5, 'round'), 3)
  t.equal(c.rounded(2.1, 'ceil'), 3)
  t.equal(c.withUnit(4, 'kg'), '4 kg')
  t.same(c.firstAndRest(1, 2, 3, 4), { first: 1, others: [3, 4] })
  t.same(c.firstAndRest(), { first: undefined, others: [] })
  t.same(c.pickLarge(10, 3, 12, 40), { found: 12, at: 1 })
  t.same(c.pickLarge(99, 3, 12), { found: undefined, at: -1 })
  t.equal(c.cleanQuote("'it''s'"), "it''s")
  t.equal(c.trimmed({ a: 1, b: undefined, c: 3 }, 7, 8), 'a,c 2')
  t.equal(c.make(5, 1), 'not a constructor')
  t.end()
})
