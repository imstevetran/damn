import assert from 'node:assert';
import { draw, options, setOptions, joined, getDefaults, made, decade, up, roll } from '../index.js';

// A helper that throws.
function positive(n) {
  if (n < 0) {
    throw new Error('negative');
  }
  return n;
}

describe('function-fields', function () {
  it('sets one function under two names', function () {
    assert.equal(options({ size: 3 }), 3);
    assert.equal(setOptions({ size: 4 }), 4);
  });

  it('passes on functions and classes of another module', function () {
    assert.equal(draw('a'), '[a]');
    assert.equal(getDefaults().size, 2);
    assert.equal(made(3), 9);
  });

  it('gives a rest function all it was called with', function () {
    assert.equal(joined('a', 'b', 'c'), '3:a-b-c');
    assert.equal(joined(), '0:');
  });

  it('rounds what is not a number as JavaScript does', function () {
    assert.equal(decade(2027), 2020);
    assert.equal(String(decade(NaN)), 'NaN');
    assert.equal(String(up(Infinity)), 'Infinity');
    assert.equal(up(1.2), 3);
  });

  it('picks at random', function () {
    const n = roll(6);
    assert.ok(n >= 0 && n < 6);
  });

  it('calls a helper that throws', function () {
    assert.equal(positive(2), 2);
  });

  it('waits', async function () {
    await Promise.resolve(1);
    assert.equal(1, 1);
  });
});
