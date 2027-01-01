// What `damn add lodash` writes in place of some of lodash's own files: the
// ones that ask which JavaScript engine they're in, keep a `Map` for browsers
// without one, or work on `Symbol`s and prototypes. The rest is ported from
// the package. Each part is a file's name after `//@`, then what it is here.
// `main` lists the functions the package gives (each is a file of its own in
// it): `template` runs JavaScript text, `create` and `mixin` work on
// prototypes, and the `_(x).a().b()` chains are left out.
//@ main
// add after ary assign assignIn assignInWith assignWith at attempt before bind bindAll bindKey camelCase
// capitalize castArray ceil chunk clamp clone cloneDeep cloneDeepWith cloneWith compact concat cond conforms
// conformsTo constant countBy curry curryRight debounce deburr defaultTo defaults defaultsDeep defer delay
// difference differenceBy differenceWith divide drop dropRight dropRightWhile dropWhile each eachRight
// endsWith entries entriesIn eq escape escapeRegExp every extend extendWith fill filter find findIndex findKey
// findLast findLastIndex findLastKey first flatMap flatMapDeep flatMapDepth flatten flattenDeep flattenDepth
// flip floor flow flowRight forEach forEachRight forIn forInRight forOwn forOwnRight fromPairs functions
// functionsIn get groupBy gt gte has hasIn head identity inRange includes indexOf initial intersection
// intersectionBy intersectionWith invert invertBy invoke invokeMap isArguments isArray isArrayBuffer
// isArrayLike isArrayLikeObject isBoolean isBuffer isDate isElement isEmpty isEqual isEqualWith isError
// isFinite isFunction isInteger isLength isMap isMatch isMatchWith isNaN isNative isNil isNull isNumber
// isObject isObjectLike isPlainObject isRegExp isSafeInteger isSet isString isSymbol isTypedArray isUndefined
// isWeakMap isWeakSet iteratee join kebabCase keyBy keys keysIn last lastIndexOf lowerCase lowerFirst lt lte
// map mapKeys mapValues matches matchesProperty max maxBy mean meanBy memoize merge mergeWith method methodOf
// min minBy multiply negate noop now nth nthArg omit omitBy once orderBy over overArgs overEvery overSome pad
// padEnd padStart parseInt partial partialRight partition pick pickBy property propertyOf pull pullAll
// pullAllBy pullAllWith pullAt random range rangeRight rearg reduce reduceRight reject remove repeat replace
// rest result reverse round sample sampleSize set setWith shuffle size slice snakeCase some sortBy sortedIndex
// sortedIndexBy sortedIndexOf sortedLastIndex sortedLastIndexBy sortedLastIndexOf sortedUniq sortedUniqBy
// split spread startCase startsWith stubArray stubFalse stubObject stubString stubTrue subtract sum sumBy tail
// take takeRight takeRightWhile takeWhile throttle times toArray toFinite toInteger toLength toLower toNumber
// toPairs toPairsIn toPath toPlainObject toSafeInteger toString toUpper transform trim trimEnd trimStart
// truncate unary unescape union unionBy unionWith uniq uniqBy uniqWith uniqueId unset unzip unzipWith update
// updateWith upperCase upperFirst values valuesIn without words wrap xor xorBy xorWith zip zipObject
// zipObjectDeep zipWith
//@ _DataView.js
module.exports = false;
//@ _ListCache.js
function ListCache(entries) {
  this.kept = new Map(entries);
  this.size = this.kept.size;
}
ListCache.prototype.clear = function () { this.kept.clear(); this.size = 0; };
ListCache.prototype['delete'] = function (key) { var had = this.kept.delete(key); this.size = this.kept.size; return had; };
ListCache.prototype.get = function (key) { return this.kept.get(key); };
ListCache.prototype.has = function (key) { return this.kept.has(key); };
ListCache.prototype.set = function (key, value) { this.kept.set(key, value); this.size = this.kept.size; return this; };
module.exports = ListCache;
//@ _MapCache.js
function MapCache(entries) {
  this.kept = new Map(entries);
  this.size = this.kept.size;
}
MapCache.prototype.clear = function () { this.kept.clear(); this.size = 0; };
MapCache.prototype['delete'] = function (key) { var had = this.kept.delete(key); this.size = this.kept.size; return had; };
MapCache.prototype.get = function (key) { return this.kept.get(key); };
MapCache.prototype.has = function (key) { return this.kept.has(key); };
MapCache.prototype.set = function (key, value) { this.kept.set(key, value); this.size = this.kept.size; return this; };
module.exports = MapCache;
//@ _Promise.js
module.exports = false;
//@ _SetCache.js
function SetCache(values) {
  this.kept = new Set(values || []);
}
SetCache.prototype.add = function (value) { this.kept.add(value); return this; };
SetCache.prototype.push = function (value) { this.kept.add(value); return this; };
SetCache.prototype.has = function (value) { return this.kept.has(value); };
module.exports = SetCache;
//@ _Stack.js
function Stack(entries) {
  this.kept = new Map(entries);
  this.size = this.kept.size;
}
Stack.prototype.clear = function () { this.kept.clear(); this.size = 0; };
Stack.prototype['delete'] = function (key) { var had = this.kept.delete(key); this.size = this.kept.size; return had; };
Stack.prototype.get = function (key) { return this.kept.get(key); };
Stack.prototype.has = function (key) { return this.kept.has(key); };
Stack.prototype.set = function (key, value) { this.kept.set(key, value); this.size = this.kept.size; return this; };
module.exports = Stack;
//@ _Symbol.js
module.exports = false;
//@ _Uint8Array.js
module.exports = false;
//@ _WeakMap.js
module.exports = false;
//@ _baseCreate.js
module.exports = function baseCreate(proto) { return {}; };
//@ _baseGetTag.js
module.exports = function baseGetTag(value) {
  return Object.prototype.toString.call(value);
};
//@ _cacheHas.js
module.exports = function cacheHas(cache, key) { return cache.has(key); };
//@ _cloneBuffer.js
module.exports = function cloneBuffer(buffer) { return buffer.slice(); };
//@ _coreJsData.js
module.exports = false;
//@ _createFlow.js
module.exports = function createFlow(fromRight) {
  return function () {
    var funcs = Array.from(arguments).flat();
    if (fromRight) funcs.reverse();
    for (var i = 0; i < funcs.length; i++) if (typeof funcs[i] != 'function') throw new TypeError('Expected a function');
    return function () {
      var result = funcs.length ? funcs[0].apply(this, arguments) : arguments[0];
      for (var k = 1; k < funcs.length; k++) result = funcs[k].call(this, result);
      return result;
    };
  };
};
//@ _createSet.js
module.exports = function createSet(values) { return new Set(values); };
//@ _defineProperty.js
module.exports = false;
//@ _equalByTag.js
var eq = require('./eq'),
    equalArrays = require('./_equalArrays');
module.exports = function equalByTag(object, other, tag, bitmask, customizer, equalFunc, stack) {
  if (tag === '[object Boolean]' || tag === '[object Date]' || tag === '[object Number]') return eq(+object, +other);
  if (tag === '[object Error]') return object.name == other.name && object.message == other.message;
  if (tag === '[object RegExp]' || tag === '[object String]') return String(object) === String(other);
  if (tag === '[object Map]' || tag === '[object Set]') {
    if (object.size != other.size && !(bitmask & 1)) return false;
    var stacked = stack.get(object);
    if (stacked) return stacked == other;
    stack.set(object, other);
    var result = equalArrays(Array.from(object), Array.from(other), bitmask | 2, customizer, equalFunc, stack);
    stack['delete'](object);
    return result;
  }
  return false;
};
//@ _equalObjects.js
var getAllKeys = require('./_getAllKeys');
var hasOwnProperty = Object.prototype.hasOwnProperty;
module.exports = function equalObjects(object, other, bitmask, customizer, equalFunc, stack) {
  var partial = (bitmask & 1) === 1,
      keys = getAllKeys(object);
  if (!partial && keys.length != getAllKeys(other).length) return false;
  for (var i = 0; i < keys.length; i++) {
    if (!(partial ? keys[i] in other : hasOwnProperty.call(other, keys[i]))) return false;
  }
  var seen = stack.get(object), seenOther = stack.get(other);
  if (seen && seenOther) return seen == other && seenOther == object;
  stack.set(object, other);
  stack.set(other, object);
  var result = true, skip = partial;
  for (var k = 0; k < keys.length && result; k++) {
    var key = keys[k], a = object[key], b = other[key], compared = undefined;
    if (customizer) compared = partial ? customizer(b, a, key, other, object, stack) : customizer(a, b, key, object, other, stack);
    if (compared === undefined) compared = a === b || equalFunc(a, b, bitmask, customizer, stack);
    if (!compared) result = false;
    if (key == 'constructor') skip = true;
  }
  if (result && !skip && object.constructor.name !== other.constructor.name) result = false;
  stack['delete'](object);
  stack['delete'](other);
  return result;
};
//@ _freeGlobal.js
module.exports = false;
//@ _getSymbols.js
module.exports = function getSymbols(object) { return []; };
//@ _getSymbolsIn.js
module.exports = function getSymbolsIn(object) { return []; };
//@ _getTag.js
module.exports = function getTag(value) {
  return Object.prototype.toString.call(value);
};
//@ _getPrototype.js
// (Only `transform` asks, to make an empty object of it.)
module.exports = function getPrototype(value) { return null; };
//@ _initCloneByTag.js
module.exports = function initCloneByTag(object, tag, isDeep) {
  if (tag === '[object Date]') return new Date(+object);
  if (tag === '[object RegExp]') return new RegExp(object.source, object.flags);
  if (tag === '[object Map]') return new Map();
  if (tag === '[object Set]') return new Set();
  return object.slice ? object.slice() : object;
};
//@ _initCloneObject.js
// (`__class` is how a port marks what made an object.)
module.exports = function initCloneObject(object) {
  var made = {};
  if (object.__class) made.__class = object.__class;
  return made;
};
//@ _isMasked.js
module.exports = function isMasked(func) { return false; };
//@ _mapToArray.js
module.exports = function mapToArray(map) { return Array.from(map); };
//@ _memoizeCapped.js
var memoize = require('./memoize');
module.exports = function memoizeCapped(func) { return memoize(func); };
//@ _metaMap.js
module.exports = false;
//@ _nativeCreate.js
module.exports = false;
//@ _nativeKeys.js
module.exports = function nativeKeys(object) { return Object.keys(object); };
//@ _nodeUtil.js
module.exports = false;
//@ _root.js
exports.isFinite = function isFinite(value) { return Number.isFinite(value); };
//@ _setToArray.js
module.exports = function setToArray(set) { return Array.from(set); };
//@ _setToString.js
module.exports = function setToString(func, string) { return func; };
//@ _setWrapToString.js
module.exports = function setWrapToString(wrapper, reference, bitmask) { return wrapper; };
//@ ary.js
module.exports = function ary(func, n, guard) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function () { var given = Array.from(arguments); return func.apply(this, guard || n == null ? given : given.slice(0, Math.max(0, n))); }; };
//@ bind.js
module.exports = function bind(func, thisArg, ...given) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function () { return func.apply(thisArg, given.concat(Array.from(arguments))); }; };
//@ bindKey.js
module.exports = function bindKey(object, key, ...given) { return function () { var func = object[key]; return func.apply(object, given.concat(Array.from(arguments))); }; };
//@ curry.js
// (A function doesn't say here how many arguments it takes.)
function collect(func, arity, given) {
  return function () {
    var more = Array.from(arguments), all = given.concat(more);
    return all.length >= arity ? func.apply(this, all) : collect(func, arity, all);
  };
}
module.exports = function curry(func, arity, guard) {
  if (typeof func != 'function') throw new TypeError('Expected a function');
  if (arity == null || guard) throw new TypeError('curry needs the number of arguments here: curry(f, 2)');
  return collect(func, arity, []);
};
//@ curryRight.js
// (A function doesn't say here how many arguments it takes.)
function collect(func, arity, given) {
  return function () {
    var more = Array.from(arguments), all = more.concat(given);
    return all.length >= arity ? func.apply(this, all) : collect(func, arity, all);
  };
}
module.exports = function curryRight(func, arity, guard) {
  if (typeof func != 'function') throw new TypeError('Expected a function');
  if (arity == null || guard) throw new TypeError('curryRight needs the number of arguments here: curryRight(f, 2)');
  return collect(func, arity, []);
};
//@ flip.js
module.exports = function flip(func) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function () { return func.apply(this, Array.from(arguments).reverse()); }; };
//@ isArguments.js
module.exports = function isArguments(value) { return false; };
//@ isArrayBuffer.js
module.exports = function isArrayBuffer(value) { return Object.prototype.toString.call(value) === '[object ArrayBuffer]'; };
//@ isBuffer.js
module.exports = function isBuffer(value) { return false; };
//@ isDate.js
module.exports = function isDate(value) { return value instanceof Date; };
//@ isFinite.js
module.exports = function isFinite(value) { return Number.isFinite(value); };
//@ isMap.js
module.exports = function isMap(value) { return value instanceof Map; };
//@ isPlainObject.js
module.exports = function isPlainObject(value) {
  if (Object.prototype.toString.call(value) !== '[object Object]') return false;
  var proto = Object.getPrototypeOf(value);
  return proto === null || proto === Object.prototype;
};
//@ isRegExp.js
module.exports = function isRegExp(value) { return value instanceof RegExp; };
//@ isSet.js
module.exports = function isSet(value) { return value instanceof Set; };
//@ memoize.js
var MapCache = require('./_MapCache');
module.exports = function memoize(func, resolver) {
  if (typeof func != 'function' || (resolver != null && typeof resolver != 'function')) throw new TypeError('Expected a function');
  var cache = new MapCache();
  return function () {
    var key = resolver ? resolver.apply(this, arguments) : arguments[0];
    if (cache.has(key)) return cache.get(key);
    var result = func.apply(this, arguments);
    cache.set(key, result);
    return result;
  };
};
//@ now.js
module.exports = function now() { return Date.now(); };
//@ parseInt.js
module.exports = function (string, radix, guard) { return parseInt(String(string == null ? '' : string).trim(), guard || radix == null ? 10 : +radix); };
//@ partial.js
module.exports = function partial(func, ...given) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function () { return func.apply(this, given.concat(Array.from(arguments))); }; };
//@ partialRight.js
module.exports = function partialRight(func, ...given) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function () { return func.apply(this, Array.from(arguments).concat(given)); }; };
//@ rearg.js
module.exports = function rearg(func, ...indexes) {
  if (typeof func != 'function') throw new TypeError('Expected a function');
  var order = indexes.flat();
  return function () {
    var given = Array.from(arguments), moved = given.slice();
    for (var i = 0; i < Math.min(order.length, given.length); i++) moved[i] = order[i] < given.length ? given[order[i]] : undefined;
    return func.apply(this, moved);
  };
};
//@ unary.js
module.exports = function unary(func) { if (typeof func != 'function') throw new TypeError('Expected a function'); return function (value) { return func.call(this, value); }; };
//@ _baseIsNative.js
module.exports = function baseIsNative(value) { return false; };
//@ _baseToString.js
module.exports = function baseToString(value) {
  if (typeof value == 'string') return value;
  if (Array.isArray(value)) {
    var parts = [];
    for (var i = 0; i < value.length; i++) parts.push(baseToString(value[i]));
    return parts.join(',');
  }
  return value + '';
};
//@ _initCloneArray.js
module.exports = function initCloneArray(array) { return []; };
