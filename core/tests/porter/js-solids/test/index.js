'use strict'

const { test } = require('tap')
const Solid = require('../')

test('a library written before classes', t => {
  const s = Solid.box(3)
  t.equal(s.count(), 3)
  t.equal(s.sum().text(), '3,6,9')
  t.equal(new Solid.Point([1, 2, 3]).text(), '1,2,3')
  t.equal(Solid.codes('Hi'), '72 105')
  t.equal(Solid.mask(0, 1, 1), true)
  t.equal(Solid.mask(2, 3, 0), false)
  t.throws(() => Solid.mask(9, 0, 0))
  t.equal(Solid.circle(2), 12.57)
  t.equal(Solid.bar(3), '###')
  t.end()
})
