'use strict'

const { test } = require('tap')
const lib = require('../')

test('the package', t => {
  const a = new lib.Counter(1)
  const b = new lib.Counter(2)
  t.equal(lib.total([a, b]), 3)
  t.ok(lib.isEven(10))
  t.notOk(lib.isEven(7))
  t.end()
})
