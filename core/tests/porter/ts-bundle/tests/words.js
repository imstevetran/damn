const assert = require('assert');
const words = require('../dist/index.js');

describe('Counter', () => {
  it('counts each word', () => {
    const c = new words.Counter().add('a').add('b').add('a');
    assert.strictEqual(c.count('a'), 2);
    assert.strictEqual(c.count('c'), 0);
  });
  it('gives the last word in capitals', () => {
    assert.strictEqual(new words.Counter().last(), undefined);
    assert.strictEqual(new words.Counter().add('one').add('two').last(), 'TWO');
  });
});

describe('Frames', () => {
  it('works out the last > once', () => {
    const frame = { src: '<a><b>' };
    assert.strictEqual(words.lastGt(frame), 5);
    frame.src = '<a>';
    assert.strictEqual(words.lastGt(frame), 5);
    assert.strictEqual(words.lastGt(null), -1);
  });
  it('remembers what was asked', () => {
    const k = {};
    words.asked(k);
    assert.strictEqual(words.asked(k), 2);
    assert.strictEqual(words.asked({}), 1);
  });
  it('fills in the options', () => {
    assert.deepStrictEqual(words.options(), { gfm: true, breaks: false });
    assert.deepStrictEqual(words.options({ gfm: false, breaks: true }), { gfm: false, breaks: true });
  });
});

describe('Text', () => {
  it('makes characters past U+FFFF', () => {
    assert.strictEqual(words.fromCode(0x1F600).length, 2);
    assert.strictEqual(words.fromCode(65), 'A');
  });
  it('finds a word at a place', () => {
    assert.ok(words.at('<![CDATA[x', '<![CDATA[', 0));
    assert.ok(words.at('ab<![CDATA[', '<![CDATA[', 2));
    assert.ok(!words.at('ab<![CDATA[', '<![CDATA[', 1));
  });
  it('encodes a link', () => {
    assert.strictEqual(words.link('/a b/é?q=1&r=#x'), '<a href="/a%20b/%C3%A9?q=1&r=#x">');
    assert.strictEqual(words.link('x', 'T'), '<a href="x" title="T">');
  });
});
