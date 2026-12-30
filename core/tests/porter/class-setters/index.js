'use strict';
class Temp {
  #c = 0;
  constructor(c) { this.#c = c; }
  get f() { return this.#c * 9 / 5 + 32; }
  set f(v) { this.#c = (v - 32) * 5 / 9; }
  get c() { return this.#c; }
  #round(n) { return Math.round(n); }
  rounded() { return this.#round(this.#c); }
}
module.exports = { Temp };
