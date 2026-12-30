'use strict';

class Shape {
  constructor(name) {
    this.name = name;
  }
  describe() {
    return 'a ' + this.name;
  }
  area() {
    return 0;
  }
  label() {
    return '<' + this.name + '>';
  }
  static kind() {
    return 'shape';
  }
}

class Rect extends Shape {
  constructor(w, h) {
    super('rect');
    this.w = w;
    this.h = h;
  }
  area() {
    return this.w * this.h;
  }
  describe() {
    return super.describe() + ' of ' + this.area();
  }
  static kind() {
    return 'flat ' + super.kind();
  }
}

class Square extends Rect {
  constructor(side) {
    super(side, side);
    this.name = 'square';
  }
  describe() {
    // Rect's describe, which calls Shape's: this stays the square.
    return super.describe() + '!';
  }
  // Shape's label, which Rect has from it.
  tag() {
    return super.label() + '#' + super.area();
  }
}

module.exports = { Shape, Rect, Square };
