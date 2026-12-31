'use strict'

const { test } = require('tap')
const shout = require('../')

test('the ES module build', t => {
  t.equal(shout('hey'), 'HEY!')
  t.end()
})
