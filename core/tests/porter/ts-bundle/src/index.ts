import type { Options } from './types';
export type * from './types';
export { char as fromCode, at, link } from './text';
export { words, wordAfter, lines, pick, remember, handle } from './scan';

interface Frame {
  src: string;
  lastGt?: number;
}

/** Counts each word, remembering the last of each. */
export class Counter<T extends string = string> {
  private readonly counts: Map<T, number> = new Map();
  #last?: T;
  public seen: T[] = [];

  add(word: T): this {
    this.counts.set(word, (this.counts.get(word) ?? 0) + 1);
    this.#last = word;
    this.seen.push(word);
    return this;
  }

  count(word: T): number {
    return this.counts.get(word) ?? 0;
  }

  /** The last word seen, in capitals (undefined before any). */
  last(): string | undefined {
    return this.seen.slice(-1).pop()?.toUpperCase();
  }
}

const cache = new WeakMap<object, number>();

/** The `>` furthest along a frame's text, worked out once. */
export function lastGt(frame: Frame | null): number {
  const found = frame ? frame.src.lastIndexOf('>') : -1;
  if (!frame) return found;
  frame.lastGt ??= found;
  const again = (frame.lastGt ??= 99);
  return again;
}

/** How many times `key` was asked about. */
export function asked(key: object): number {
  let n = cache.get(key) ?? 0;
  n += 1;
  cache.set(key, n);
  return n;
}

/** The options with their defaults. */
export function options(given?: Partial<Options>): Options {
  const o: Partial<Options> = { ...given };
  o.gfm ??= true;
  o.breaks ||= false;
  return o as Options;
}
