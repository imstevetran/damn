'use strict'

// A counter whose `bump` reads the record it's called on.
function counter (start) {
  const c = { count: start, step: 1 }
  c.bump = function (by) {
    this.count += by === undefined ? this.step : by
    return this.count
  }
  return c
}

// Hooks that can be overridden: a new hook runs first, and the old one runs
// when the new one gives false, each with the same `this`.
function override (hooks, name, hook) {
  const prev = hooks[name]
  hooks[name] = function (...args) {
    let ret = hook.apply(this, args)
    if (ret === false) {
      ret = prev.apply(this, args)
    }
    return ret
  }
}

// A function called with a `this` it's given.
function callWith (f, self, x) {
  return f.call(self, x)
}

// A function that reads `this`, called on its own: `this` is undefined.
function alone (f) {
  return f(1)
}

module.exports = { counter, override, callWith, alone }
