'use strict'

module.exports = (counters) => counters.reduce((sum, c) => sum + c.count, 0)
