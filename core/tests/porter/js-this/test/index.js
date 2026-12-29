'use strict'

const { test } = require('tap')
const { counter, override, callWith, alone } = require('../')

test('a function reads the record it is called on', t => {
  const c = counter(10)
  t.equal(c.bump(), 11)
  t.equal(c.bump(5), 16)
  t.equal(c.count, 16)
  const d = counter(0)
  d.bump = c.bump
  t.equal(d.bump(), 1)
  t.equal(c.count, 16)
  t.end()
})

test('hooks run with the same this', t => {
  const hooks = {
    name: 'base',
    label: function (x) { return this.name + ':' + x }
  }
  override(hooks, 'label', function (x) {
    if (x === 'skip') return false
    return this.name.toUpperCase() + '!' + x
  })
  t.equal(hooks.label('a'), 'BASE!a')
  t.equal(hooks.label('skip'), 'base:skip')
  const other = { name: 'other', label: hooks.label }
  t.equal(other.label('b'), 'OTHER!b')
  t.end()
})

test('call and apply give this', t => {
  const f = function (x) { return this.n * x }
  t.equal(callWith(f, { n: 3 }, 4), 12)
  t.equal(f.apply({ n: 2 }, [5]), 10)
  t.equal(alone(function (x) { return this === undefined ? 'none' : 'some' }), 'none')
  t.end()
})
