'use strict'

const t = require('tap')
const { firstWord, lookup } = require('../lib/words')
const cases = require('./fixtures/words')

t.equal(firstWord('  hello there'), 'hello')
t.equal(firstWord('123 456'), '')

const found = []
for (const [table, key, fallback = 'never'] of cases) {
  found.push(lookup(table, key, fallback))
}
t.same(found, ['apple', 'none', 'banana'])
const plain = { has: (k) => k === 'x', get: (k) => k + '!' }
t.equal(lookup(plain, 'x', '-'), 'x!')
t.equal(lookup(plain, 'y', '-'), '-')
