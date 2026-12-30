'use strict';
const assert = require('assert');
const { Temp } = require('..');
describe('temp', function () {
  it('reads', function () { assert.strictEqual(new Temp(100).f, 212); });
  it('changes through the setter', function () { const t = new Temp(0); t.f += 18; assert.strictEqual(t.c, 10); });
  it('sets', function () { const t = new Temp(0); t.f = 50; assert.strictEqual(t.c, 10); assert.strictEqual(t.rounded(), 10); });
});
