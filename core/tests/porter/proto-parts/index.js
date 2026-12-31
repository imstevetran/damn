'use strict'

const { Scanner } = require('./lib/scanner')

// An object with its own replace, as marked's edit() has.
function edit (source) {
  const obj = {
    replace: (name, val) => {
      source = source.replace(name, val)
      return obj
    },
    get: () => source
  }
  return obj
}

class Doc {
  constructor (text) {
    this.parts = []
    this.parts.links = {}
    this.text = text
  }

  add (part) {
    this.parts.push(part)
    return this.parts.length
  }

  link (name, url) {
    this.parts.links[name] = url
    return Object.keys(this.parts.links).length
  }

  async load () {
    return this.text
  }
}

const proto = Doc.prototype
const methods = { add: proto.add, link: Doc.prototype.link }

function isPlainDoc (d) {
  return Object.getPrototypeOf(d) === Doc.prototype
}

function blank () {
  return Object.create(Doc.prototype)
}

function addWith (d, part) {
  return methods.add.call(d, part)
}

function first (text) {
  const match = /b+/.exec(text)
  return match.index + ':' + match.input
}

function made (text) {
  const make = Scanner.make
  const S = Scanner
  return make(text).word(0) + ' ' + new S(text).word(2)
}

function guarded (d, part) {
  let done = false
  try {
    d.add(part)
    done = true
  } finally {
    d.text = done ? 'ok' : 'failed'
  }
  return d.text
}

function later () {
  return Promise.resolve(1)
}

module.exports = { edit, Doc, isPlainDoc, blank, addWith, first, made, guarded, later }
