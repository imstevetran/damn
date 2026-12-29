'use strict'

const { test } = require('tap')
const { make, kinds } = require('../')

test('classes that extend classes', t => {
  const sq = make('square', 3)
  t.equal(sq.describe(), 'square with 4 sides, area 9')
  t.equal(sq.area(), 9)
  t.equal(sq.w, 3)
  t.equal(kinds(sq), 'true,true,true')
  const r = make('rectangle', 2, 5)
  t.equal(r.describe(), 'rectangle with 4 sides, area 10')
  t.equal(kinds(r), 'true,true,false')
  t.ok(r.check(10))
  t.notOk(make('rectangle', 4, 4).check(10))
  const b = make('blob')
  t.equal(b.describe(), 'soft with 0 sides, area 0')
  t.equal(b.label, 'blob')
  t.equal(kinds(b), 'true,false,false')
  t.equal(kinds(make('dot')), 'true,false,false')
  t.end()
})
