// Everything of ./lib/shapes.js, some of ./lib/units.js, and one of its own.
export * from './lib/shapes.js';
export { metres as m, feet } from './lib/units.js';

export function describe(name, sides) {
  return name + ' has ' + sides + ' sides';
}
