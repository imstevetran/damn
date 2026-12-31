import { defaults, Box } from './lib/parts.js';

let last = 0;

export function draw(text) {
  return '[' + text + ']';
}

// Two names for one function.
draw.options =
  draw.setOptions = function (options) {
    last = options.size;
    return last;
  };

// Another module's function, and its class, as values.
draw.getDefaults = defaults;
draw.Box = Box;

function join(...parts) {
  return parts.length + ':' + parts.join('-');
}
draw.join = join;

export const options = draw.options;
export const setOptions = draw.setOptions;
export const joined = draw.join;
export { defaults as getDefaults, Box as Shape } from './lib/parts.js';

export function made(size) {
  return new Box(size).area();
}

export function decade(year) {
  return Math.floor(year / 10) * 10;
}

export function up(x) {
  return Math.ceil(x) + 1;
}

export function roll(sides) {
  return Math.floor(Math.random() * sides);
}
