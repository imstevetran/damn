'use strict'

// Picked when the module loads, as a debug logger is.
const loud = 'abc'.length > 2
const greet = loud
  ? function (name) { return 'HELLO ' + name.toUpperCase() }
  : function (name) { return 'hello ' + name }

module.exports = greet
