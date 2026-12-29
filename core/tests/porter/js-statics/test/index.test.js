import { test } from 'node:test'
import assert from 'node:assert'
import { run, shouts } from '../index.js'

test('statics of a class from another module', () => {
  assert.strictEqual(run('ab'), 'AB.')
  assert.strictEqual(run('ab', { upper: false }), 'ab.')
  assert.strictEqual(run('hey!', { upper: false }), 'hey!')
  assert.strictEqual(shouts('?'), 'mark')
  assert.strictEqual(shouts('a'), 'word')
})
