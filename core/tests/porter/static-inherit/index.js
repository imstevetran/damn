'use strict';

class Unit {
  static parse(text) {
    return parseFloat(text);
  }
  static describe(n) {
    return n + ' ' + 'units';
  }
}
Unit.zero = 0;

class Metre extends Unit {
  static describe(n) {
    return n + ' m';
  }
}

class Centimetre extends Metre {}

// The subclass's statics as the module reads them.
function total(texts) {
  let sum = Metre.zero;
  for (const t of texts) sum += Centimetre.parse(t);
  return Centimetre.describe(sum);
}

module.exports = { Unit, Metre, Centimetre, total };
