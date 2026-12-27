// A default for a parameter of a function that's a value, twice over.
const repeat = (n = 2) => (s, times = n) => s.repeat(times);

export function twice(s) {
  return repeat()(s);
}

export const shout = function (s) {
  return s.toUpperCase();
};

const quiet = (s) => s.toLowerCase();

export { quiet };

// A value, not a function, with no semicolon of its own.
export let separator = '-'
