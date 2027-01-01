'use strict'
class CommanderError extends Error {
  constructor(exitCode, code, message) {
    super(message)
    Error.captureStackTrace(this, this.constructor)
    this.name = this.constructor.name
    this.code = code
    this.exitCode = exitCode
  }
}
class InvalidArgumentError extends CommanderError {
  constructor(message) { super(1, 'commander.invalidArgument', message); if (Error.captureStackTrace) Error.captureStackTrace(this, this.constructor); this.name = this.constructor.name }
}
class Parse extends SyntaxError { constructor(m, at) { super(m + ' at ' + at); this.at = at } }
function kinds(which) {
  try {
    if (which === 0) throw new InvalidArgumentError('bad')
    if (which === 1) throw new Parse('odd', 3)
    if (which === 2) throw TypeError('plain')
    if (which === 3) throw new CommanderError(2, 'c', 'm')
    return 'none'
  } catch (e) {
    return [e.message, e instanceof Error, e instanceof CommanderError, e instanceof InvalidArgumentError, e instanceof SyntaxError, e.code || '-', e.name === undefined ? '?' : e.name]
  }
}
function fail() { throw new Parse('odd', 3) }
function seq(a) { let x = 1; const r = (x = a, x++, x * 2); return [r, x, a || (x = 9), x, Math.max(1, 5, 3), Math.min(), Math.max(...[4, 7]), (255).toString(16)] }
function put(xs) { let i = 0; const v = xs[i++] = 7; let y = 0; const z = xs.length > 5 || y++; return [xs, i, v, y, z] }
function coded(n) {
  const err = new TypeError('odd value')
  err.code = 'E_ODD'
  try { if (n) throw err; null.x } catch (e) { return [e.code, e.name, String(e), e instanceof TypeError, e instanceof RangeError, '' + e] }
}
module.exports = { coded, kinds, fail, seq, put }
