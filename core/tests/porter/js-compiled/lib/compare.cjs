"use strict";
exports.over = over;
exports.trimmed = trimmed;

function over(limit, value) {
  return value > limit;
}

function trimmed(options, ...rest) {
  const result = Object.assign({}, options);
  for (const key in options) {
    if (options[key] === undefined) {
      delete result[key];
    }
  }
  return Object.keys(result).join(",") + " " + rest.length;
}
