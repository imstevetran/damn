const assert = require('assert')
const b = require('../index')

describe('everyday JavaScript', function () {
  it('changes things in order', function () {
    assert.deepEqual(b.order2([4, 5, 6, 7]), [456, 3, [1, 1, 4, 1, 5, 2], 6, 4, 3, 1, 2, 3, 3, 11])
    assert.deepEqual(b.order(), [[1, 1, 2, 2], [0, 1, 1, 2], 6, [1, 9, 9], [44, 3, 7]])
    assert.deepEqual(b.swap(1, 2), [2, 1, 1, { "deep": [2], "z": 5 }])
    assert.deepEqual(b.seq(4), [10, 5, 4, 5, 5, Infinity, 7, "ff"])
    assert.deepEqual(b.seq(0), [2, 1, 9, 9, 5, Infinity, 7, "ff"])
    assert.deepEqual(b.put([1, 2]), [[7, 2], 1, 7, 1, 0])
  })

  it('has errors with names and fields', function () {
    assert.deepEqual(b.kinds(0), ["bad", true, true, true, false, "commander.invalidArgument", "InvalidArgumentError"])
    assert.deepEqual(b.kinds(1), ["odd at 3", true, false, false, true, "-", "SyntaxError"])
    assert.deepEqual(b.kinds(2), ["plain", true, false, false, false, "-", "TypeError"])
    assert.deepEqual(b.kinds(3), ["m", true, true, false, false, "c", "CommanderError"])
    assert.deepEqual(b.kinds(4), "none")
    assert.deepEqual(b.coded(1), ["E_ODD", "TypeError", "TypeError: odd value", true, false, "TypeError: odd value"])
  })

  it('decodes addresses and base64', function () {
    assert.deepEqual(b.dec("a%20b%2Fc"), ["a b/c", "a b%2Fc"])
    assert.deepEqual(b.dec("%C3%A9%E2%82%AC%F0%9F%98%80"), ["é€😀", "é€😀"])
    assert.deepEqual(b.dec("%"), ["URIError", "URI malformed", true])
    assert.deepEqual(b.dec("%C3"), ["URIError", "URI malformed", true])
    assert.deepEqual(b.dec("%ff"), ["URIError", "URI malformed", true])
    assert.deepEqual(b.dec("%3B%2C+%41"), [";,+A", "%3B%2C+A"])
    assert.deepEqual(b.decs(["%20", "%41"]), [" ", "A"])
    assert.deepEqual(b.b64(""), ["", true, "a", "The string to be decoded is not correctly encoded."])
    assert.deepEqual(b.b64("a"), ["YQ==", true, "a", "The string to be decoded is not correctly encoded."])
    assert.deepEqual(b.b64("ab"), ["YWI=", true, "a", "The string to be decoded is not correctly encoded."])
    assert.deepEqual(b.b64("abc"), ["YWJj", true, "a", "The string to be decoded is not correctly encoded."])
    assert.deepEqual(b.b64("abcd"), ["YWJjZA==", true, "a", "The string to be decoded is not correctly encoded."])
  })

  it('writes JSON as asked', function () {
    assert.deepEqual(b.text({ "a": 1, "b": [1, { "c": null }], "e": {  }, "f": [], "g": "q\"\n" }), ["{\n  \"a\": 1,\n  \"b\": [\n    1,\n    {\n      \"c\": null\n    }\n  ],\n  \"e\": {},\n  \"f\": [],\n  \"g\": \"q\\\"\\n\"\n}", "{\n--\"a\": 1,\n--\"b\": [\n----1,\n----{\n------\"c\": null\n----}\n--],\n--\"e\": {},\n--\"f\": [],\n--\"g\": \"q\\\"\\n\"\n}", "{\"a\":1,\"b\":[1,{}]}", "{\"a\":2,\"b\":[2,{\"c\":null}],\"e\":{},\"f\":[],\"g\":\"q\\\"\\n\"}", "{\n          \"a\": 1,\n          \"b\": [\n                    1,\n                    {\n                              \"c\": null\n                    }\n          ],\n          \"e\": {},\n          \"f\": [],\n          \"g\": \"q\\\"\\n\"\n}"])
  })

  it('has the rest', function () {
    assert.deepEqual(b.is(), [true, false, true, false, true, false, true])
    assert.deepEqual(b.vals(), [[[2]], [1, 2], [{ "a": 1 }]])
    assert.deepEqual(b.spread([1, [2], 3]), [[1, [2], 3], [1, 2, 3], [0, 1, 2], 9, [1, 1, [2]]])
    assert.deepEqual(b.slug("Crème Brûlée"), "creme brulee")
    assert.deepEqual(b.isB("a"), true)
  })

  it('makes keys as it goes', function () {
    const k = b.keys(4)
    assert.deepEqual(Object.keys(k), ["z", "alpha", "k4", "b", "beta"])
    assert.equal(k.alpha, 4)
    assert.equal(k.z, 3)
  })

  it('throws its own errors', function () {
    assert.throws(() => b.fail(), /odd at 3/)
  })

  it('reads what Babel writes', function () {
    assert.deepEqual(b.greet("Ann"), "hi Ann!")
    assert.deepEqual(b.greet("Ann", { hi: "yo" }, "?"), "yo Ann?")
    assert.deepEqual(b.names(), ["String", "Number", "Boolean", "Array", "Object", "Map", "RegExp", "Date"])
    assert.deepEqual(b.own("k", 1), ["k"])
    assert.deepEqual(b.proto(), [[true, true], [true, true], [false, false], [false, false], [false, false], [false, false], [false, false], [false, false], [false, false], [false, false], [false, false], [false, false]])
  })

  it('reads patterns as JavaScript does', function () {
    assert.deepEqual(b.patterns("12").map(String), ["false", "false", "true", "false", "false", "true", "12", "12"])
    assert.deepEqual(b.patterns("😀").map(String), ["true", "true", "true", "false", "false", "false", "NaN", "😀"])
    assert.deepEqual(b.patterns("ｆ").map(String), ["false", "false", "true", "false", "false", "true", "NaN", "ｆ"])
    assert.deepEqual(b.patterns("a..b...").map(String), ["false", "false", "true", "false", "false", "false", "NaN", "a<2>b<3>"])
    assert.deepEqual(b.patterns("<").map(String), ["false", "false", "true", "true", "false", "true", "NaN", "<"])
    assert.deepEqual(b.patterns("0x1F").map(String), ["false", "false", "true", "false", "false", "true", "31", "0x1F"])
    assert.deepEqual(b.patterns("\n").map(String), ["false", "false", "false", "false", "false", "true", "0", "\n"])
    assert.deepEqual(b.patterns("a{,2}").map(String), ["false", "false", "true", "false", "true", "false", "NaN", "a{,2}"])
  })

  it('reads an object with getters, and JavaScript\'s methods by name', function () {
    assert.deepEqual(b.grow(1), 8)
    assert.deepEqual(b.grow(2), 20)
    assert.deepEqual(b.format("a%20b"), "a%20b")
    assert.deepEqual(b.format("a%20b", "A"), "a+b")
    assert.deepEqual(b.known("toString"), true)
    assert.deepEqual(b.known("name"), false)
    assert.deepEqual(b.bare("toString", 1), ["toString"])
    assert.deepEqual(b.date(0), "1970-01-01T00:00:00.000Z")
    assert.deepEqual(b.test("aaa"), true)
    assert.deepEqual(b.test("ab"), false)
    assert.deepEqual(b.joins([1]), true)
    assert.deepEqual(b.joins({"join":1}), false)
    assert.deepEqual(b.joins(null), false)
    assert.deepEqual(b.add([1], [2, 3]), [1, 2, 3])
    assert.deepEqual(b.pair(72, 105), "Hi")
    assert.deepEqual(b.holes(), [false, true, "0,2"])
    assert.deepEqual(b.at("ab12"), "2:12")
    assert.deepEqual(b.at("ab"), "none")
    assert.deepEqual(b.sign(-1), "less")
    assert.deepEqual(b.sign(0), "same")
    assert.deepEqual(b.sign(5), "more")
    assert.deepEqual(b.bytes(), [0, 0, 1, 2, 0])
  })
})
