import { twice, shout as loud, quiet, separator } from './util.js';

const join = (a, b) => {
  return a + separator + b;
};

/**
 * Two words: the first twice and loud, the second quiet.
 */
export default function words(a, b) {
  return join(loud(twice(a)), quiet(b));
}
