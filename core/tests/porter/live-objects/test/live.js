const assert = require('assert')
const b = require('../')
describe('objects and functions as JavaScript has them', () => {
  it('hands classes on with their statics', () => {
    assert.deepEqual(b.shapeOf(4, 3), 13)
    assert.deepEqual(b.shapeOf(1, 3), 1)
    assert.deepEqual(b.shapeOf(9, 3), -1)
  })
  it('sees what a prototype gets later', () => {
    assert.deepEqual(b.points(), [2, true, 3, 7, 'P5', 6, 'P7', 5])
  })
  it('keeps fields on functions', () => {
    assert.deepEqual(b.counted(), [2, 5, 'n5', true, false])
  })
  it('tells the same from alike', () => {
    assert.deepEqual(b.same({ a: 1 }, { a: 1 }), [false, true, false, false])
    const x = { a: 1 }
    assert.deepEqual(b.same(x, x), [true, true, false, true])
    assert.deepEqual(b.without([{ a: 1 }, x, x], x), 1)
  })
  it('fills in defaults', () => {
    assert.deepEqual(b.range(1), [1, 2])
    assert.deepEqual(b.range(1, 4), [1, 2, 3])
    assert.deepEqual(b.range(4, 1), [4, 3, 2])
    assert.deepEqual(b.range(1, undefined, 5), [1])
  })
  it('has the methods of texts and lists', () => {
    assert.deepEqual(b.texts(' \u00e9 x'), ['\u00e9 x', ' \u00c9 X', 5, true, true])
    assert.deepEqual(b.lists([3, 1, 2]), [[[0, 3], [1, 1], [2, 2]], [0, 1, 2], [9, 1, 2], [3, 2, 1], [3, 2], [3, 1, 2]])
    assert.deepEqual(b.WORDS, ['a', 'b', 'c'])
    assert.deepEqual(b.WORDS.length, 3)
  })
  it('knows symbols and copies', () => {
    assert.deepEqual(b.symbols(), ['symbol', true, false])
    assert.deepEqual(b.copies(), [{ n: { m: [1] } }, { n: { m: [1, 2] } }])
  })
})
