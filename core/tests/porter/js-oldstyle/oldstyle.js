(function (root, factory) {
  if (typeof define === 'function' && define.amd) {
    define([], factory)
  } else if (typeof module === 'object' && typeof exports !== 'undefined') {
    module.exports = factory()
  } else {
    root.Old = factory()
  }
}(this, function moduleFactory () {
  'use strict'

  // The host's global object, wherever the code runs.
  var global = (function () {
    if (typeof self !== 'undefined') { return self }
    if (typeof window !== 'undefined') { return window }
    if (typeof global !== 'undefined') { return global }
    return {}
  })()

  var IN_WORKER = !global.document && !!global.postMessage
  var Old = {}
  Old.chunks = chunks
  Old.download = download
  Old.WORKERS = !IN_WORKER && !!global.Worker
  Old.Strings = Strings
  Old.counts = counts
  Old.isDate = isDate
  if (typeof BUILD_FOR_BROWSER === 'undefined') {
    Old.target = 'node'
  }

  function chunks (text, config) {
    var streamer = new Strings(config || {})
    return streamer.stream(text)
  }

  // A browser's: a request for a file.
  function download (url) {
    var xhr = new XMLHttpRequest()
    xhr.open('GET', url, false)
    return xhr.responseText
  }

  function replaceConfig (config) {
    var configCopy = copy(config)
    this._config = configCopy
    this._handle = new Handle(configCopy)
    this._handle.streamer = this
  }

  function Base (config) {
    this._finished = false
    this._out = []
    replaceConfig.call(this, config)

    this.parseChunk = function (chunk) {
      remember.call(this, chunk)
      this._out.push(this._handle.parse(chunk))
      if (this._finished) return this._out.join('|')
      return this._nextChunk()
    }

    function remember (chunk) {
      this.last = chunk
    }
  }

  function Strings (config) {
    config = config || {}
    Base.call(this, config)

    var remaining
    this.stream = function (s) {
      remaining = s
      return this._nextChunk()
    }
    this._nextChunk = function () {
      var size = this._config.size || 2
      var chunk = remaining.substring(0, size)
      remaining = remaining.substring(size)
      this._finished = !remaining
      return this.parseChunk(chunk)
    }
  }
  Strings.prototype = Object.create(Base.prototype)
  Strings.prototype.constructor = Strings

  function Handle (config) {
    var self = this
    var count = 0
    this.parse = function (text) {
      count++
      return self.shout(text) + count
    }
    this.shout = function (t) {
      return config.upper ? t.toUpperCase() : t
    }
  }

  // Words and how often each comes, in an object with no prototype.
  function counts (words) {
    var seen = Object.create(null)
    var out = []
    for (var i = 0; i < words.length; i++) {
      var w = words[i]
      if (!seen[w]) {
        seen[w] = 1
        out.push(w)
      } else {
        seen[w] = seen[w] + 1
        out.push(w + seen[w])
      }
    }
    return out.join(' ')
  }

  function isDate (v) {
    return v != null && v.constructor === Date
  }

  function copy (obj) {
    if (typeof obj !== 'object' || obj === null) return obj
    var cpy = Array.isArray(obj) ? [] : {}
    for (var key in obj) cpy[key] = copy(obj[key])
    return cpy
  }

  return Old
}))
