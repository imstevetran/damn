'use strict';
const assert = require('assert');
const { Shape, Rect, Square } = require('..');

describe('super', function () {
  it('calls the parent method on this object', function () {
    assert.strictEqual(new Rect(2, 3).describe(), 'a rect of 6');
  });
  it('goes up more than one class', function () {
    assert.strictEqual(new Square(4).describe(), 'a square of 16!');
    assert.strictEqual(new Square(4).tag(), '<square>#16');
  });
  it('calls a static parent method', function () {
    assert.strictEqual(Rect.kind(), 'flat shape');
    assert.strictEqual(new Shape('dot').describe(), 'a dot');
  });
});
