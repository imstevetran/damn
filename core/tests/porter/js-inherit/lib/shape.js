'use strict'

class Shape {
  sides = 0

  constructor (name) {
    this.name = name
  }

  area () {
    return 0
  }

  describe () {
    return this.name + ' with ' + this.sides + ' sides, area ' + this.area()
  }

  check (limit) {
    return this.area() <= limit
  }
}

exports.Shape = Shape
