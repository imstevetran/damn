'use strict'

const { test } = require('tap')
const Old = require('../')

test('constructors written as functions', t => {
  t.equal(Old.chunks('abcde'), 'ab1|cd2|e3')
  t.equal(Old.chunks('abcdef', { size: 4, upper: true }), 'ABCD1|EF2')
  t.equal(Old.WORKERS, false)
  const s = new Old.Strings({ size: 1 })
  t.equal(s.stream('xy'), 'x1|y2')
  t.equal(s.last, 'y')
  t.equal(Old.counts(['a', '__proto__', 'toString', '__proto__', 'a']), 'a __proto__ toString __proto__2 a2')
  t.ok(Old.isDate(new Date(0)))
  t.notOk(Old.isDate('2024'))
  t.equal(Old.target, 'node')
  t.throws(() => Old.download('https://example.com/a.csv'))
  t.end()
})
