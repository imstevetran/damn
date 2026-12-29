"use strict";
exports.toSeconds = exports.durationSeconds = durationSeconds;
exports.rounded = rounded;
exports.withUnit = withUnit;
exports.firstAndRest = firstAndRest;
exports.pickLarge = pickLarge;
exports.cleanQuote = cleanQuote;
exports.make = make;
var _index = require("./constants.cjs");

function durationSeconds(duration) {
  const { hours = 0, minutes = 0, seconds: secs = 0 } = duration;
  return (hours * _index.minutesInHour + minutes) * _index.secondsInMinute + secs;
}

function rounded(value, method) {
  const round = method ? Math[method] : Math.trunc;
  const result = round(value);
  return result === 0 ? 0 : result;
}

function withUnit(value, unit) {
  const tagged = { value };
  tagged[_index.unitSymbol] = (v) => v + " " + unit;
  return tagged[_index.unitSymbol](value);
}

function firstAndRest(...items) {
  const [first, , ...others] = items;
  return { first, others };
}

function pickLarge(context, ...values) {
  const larger = (0, _index2.over).bind(null, context);
  return { found: values.find(larger), at: values.findIndex(larger) };
}

function cleanQuote(text) {
  return text.match(/^'([^]*?)'?$/)[1];
}

function make(Kind, value) {
  try {
    return new Kind(value);
  } catch (e) {
    return "not a constructor";
  }
}
var _index2 = require("./compare.cjs");
