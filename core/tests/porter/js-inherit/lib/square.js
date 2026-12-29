'use strict'

const shape = require('./shape')

class Rectangle extends shape.Shape {
  sides = 4

  constructor (w, h) {
    super('rectangle')
    this.w = w
    this.h = h
  }

  area () {
    return this.w * this.h
  }
}

class Square extends Rectangle {
  constructor (side) {
    super(side, side)
    this.name = 'square'
  }
}

class Blob extends shape.Shape {
  label = 'blob'
}

exports.Rectangle = Rectangle
exports.Square = Square
exports.Blob = Blob
