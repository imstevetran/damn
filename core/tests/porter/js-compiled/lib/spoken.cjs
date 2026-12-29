"use strict";
exports.spoken = spoken;

function spoken(n) {
  return new Intl.NumberFormat("en").format(n);
}
