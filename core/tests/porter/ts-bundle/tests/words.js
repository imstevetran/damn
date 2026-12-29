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

describe('Scanning', () => {
  it('finds every word and where it starts', () => {
    assert.deepStrictEqual(words.words('ab, cd e'), ['ab@0', 'cd@4', 'e@7']);
    assert.deepStrictEqual(words.words('42'), []);
  });
  it('goes through the matches one by one', () => {
    assert.strictEqual(words.wordAfter('one two three', 5), 'two');
    assert.strictEqual(words.wordAfter('one two three', 9), 'three');
    assert.strictEqual(words.wordAfter('one two', 99), undefined);
    assert.strictEqual(words.wordAfter('single', 0), undefined);
  });
  it('numbers the lines', () => {
    assert.deepStrictEqual(words.lines('a\nbb\n\nc'), ['1:a', '2:bb', '3:']);
  });
  it('picks a number or a word, and spends', () => {
    assert.strictEqual(words.pick('12-x', null, 1), '12/12/x');
    assert.strictEqual(words.pick('ab', { left: 5 }, 2), 'ab/ab/');
    assert.strictEqual(words.pick('-z', { left: 1 }, 2), 'ok!//z');
  });
  it('makes its set once', () => {
    assert.strictEqual(words.remember('a'), 1);
    assert.strictEqual(words.remember('b'), 2);
    assert.strictEqual(words.remember('a'), 2);
  });
  it('calls a handler by name', () => {
    assert.strictEqual(words.handle('up', 'hi'), 'HI');
    assert.strictEqual(words.handle('down', 'hi'), 'hi');
    assert.strictEqual(words.handle('toString', 'hi'), 'hi');
  });
});
