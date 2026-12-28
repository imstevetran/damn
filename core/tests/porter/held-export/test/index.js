var assert = require('assert');
var welcome = require('..');

describe('welcome', function () {
  it('greets through the function the module picked', function () {
    assert.strictEqual(welcome(['ann', 'bo']), 'HELLO ANN, HELLO BO');
  });
});
