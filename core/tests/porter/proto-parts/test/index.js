var assert = require('assert');
var parts = require('..');

describe('proto parts', function () {
  it('calls an object\'s own replace', function () {
    assert.strictEqual(parts.edit('a-b-c').replace('-', '+').replace(/c/, 'd').get(), 'a+b-d');
  });
  it('keeps named fields on an array', function () {
    var d = new parts.Doc('x');
    assert.strictEqual(d.add('p'), 1);
    assert.strictEqual(d.link('home', '/'), 1);
    assert.strictEqual(d.link('about', '/about'), 2);
    assert.strictEqual(d.parts.links.about, '/about');
    assert.strictEqual(d.parts.length, 1);
  });
  it('reads a prototype and its methods as values', function () {
    var d = new parts.Doc('x');
    assert.strictEqual(parts.addWith(d, 'q'), 1);
    assert.strictEqual(parts.isPlainDoc(d), true);
    assert.strictEqual(parts.isPlainDoc({}), false);
    assert.strictEqual(parts.isPlainDoc(parts.blank()), true);
  });
  it('reads exec\'s index, input and groups', function () {
    assert.strictEqual(parts.first('aabbc'), '2:aabbc');
    assert.strictEqual(parts.made('hi there'), 'hi@0 there@3');
  });
  it('passes on what a try with only a finally throws', function () {
    var d = new parts.Doc('x');
    assert.strictEqual(parts.guarded(d, 'p'), 'ok');
  });
  it('leaves async parts out, saying so', function () {
    assert.throws(function () { parts.later(); }, /isn't ported yet/);
    var d = new parts.Doc('x');
    assert.throws(function () { d.load(); }, /isn't ported yet/);
  });
});
