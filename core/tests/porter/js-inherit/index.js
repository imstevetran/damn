'use strict'

const { Shape } = require('./lib/shape')
const { Rectangle, Square, Blob } = require('./lib/square')

function kinds (s) {
  return [s instanceof Shape, s instanceof Rectangle, s instanceof Square].join(',')
}

function make (kind, a, b) {
  if (kind === 'square') return new Square(a)
  if (kind === 'rectangle') return new Rectangle(a, b)
  if (kind === 'blob') return new Blob('soft')
  return new Shape(kind)
}

module.exports = { make, kinds }
