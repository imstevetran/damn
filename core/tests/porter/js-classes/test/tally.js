'use strict'

const { test } = require('tap')
const Tally = require('../lib/tally')
const Counter = require('../lib/counter')

test('bumps either kind', t => {
  const a = new Counter(1)
  const tally = new Tally()
  t.equal(Tally.bumpAll([a, tally, new Counter(5)]), 2)
  t.equal(a.count, 2)
  t.equal(tally.kinds, 1)
  t.end()
})
