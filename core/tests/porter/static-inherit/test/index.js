'use strict';
const assert = require('assert');
const { Metre, Centimetre, total } = require('..');

describe('statics passed down', function () {
  it('reads the parent statics in the module', function () {
    assert.strictEqual(total(['1.5', '2']), '3.5 m');
  });
  it('has the parent statics from outside', function () {
    assert.strictEqual(Metre.parse('4'), 4);
    assert.strictEqual(Centimetre.zero, 0);
  });
  it('keeps its own over the parent one', function () {
    assert.strictEqual(Centimetre.describe(2), '2 m');
  });
});
