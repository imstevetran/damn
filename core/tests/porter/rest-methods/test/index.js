var assert = require('assert');
var restMethods = require('..');

describe('rest methods', function () {
  it('gives a constructor every argument', function () {
    var bag = new restMethods.Bag(1, 2);
    assert.deepStrictEqual(bag.items, [1, 2]);
  });
  it('gives a method every argument, after the ones it names', function () {
    var bag = new restMethods.Bag();
    assert.strictEqual(restMethods.count(bag), 3);
    assert.strictEqual(bag.label('n', 4, 5), 'n:4,5');
    assert.strictEqual(bag.label('none'), 'none:');
  });
});
