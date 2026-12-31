import assert from 'assert';
import { square, triangle, PI_ISH, m, feet, describe as say } from '../index.js';

describe('passed-on names', function () {
  it('has everything of shapes', function () {
    assert.strictEqual(square(3), 9);
    assert.strictEqual(triangle(4, 3), 6);
    assert.strictEqual(PI_ISH, 3.14);
  });
  it('has the units it names, one renamed', function () {
    assert.strictEqual(m(10), 3.05);
    assert.strictEqual(feet(1), 3.28);
  });
  it('has its own', function () {
    assert.strictEqual(say('a square', 4), 'a square has 4 sides');
  });
});
