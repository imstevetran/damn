const word = /[a-z]+/g;

/** Every word with where it starts. */
export function words(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(word)) {
    out.push(m[0] + '@' + m.index);
  }
  return out;
}

/** The first word ending at or after `pos`, through the iterator. */
export function wordAfter(text: string, pos: number): string | undefined {
  const all = text.includes(' ') ? text.matchAll(word) : undefined;
  let m = all?.next().value;
  while (m && m.index + m[0].length < pos) {
    m = all!.next().value;
  }
  return m ? m[0] : undefined;
}

/** Lines of text, each with its number (a `for` whose test sets `end`). */
export function lines(text: string): string[] {
  const out: string[] = [];
  let n = 0;
  for (let start = 0, end; (end = text.indexOf('\n', start)) >= 0; start = end + 1) {
    n++;
    out.push(n + ':' + text.slice(start, end));
  }
  return out;
}

/** `(a = x) || (a = y)`, `c && (k.left -= n) < 0`, and `[a, b] = f()`. */
export function pick(text: string, budget: { left: number } | null, cost: number): string {
  let cap;
  let spent = 'ok';
  if ((cap = /^\d+/.exec(text)) || (cap = /^[a-z]+/.exec(text))) {
    spent = cap[0];
  }
  if (budget && (budget.left -= cost) < 0) {
    spent += '!';
  }
  let first, second;
  [first, second] = text.split('-');
  return spent + '/' + first + '/' + (second ?? '');
}

let seen: Set<string> | undefined;

/** A set made the first time it's needed. */
export function remember(word: string): number {
  (seen ??= new Set()).add(word);
  return seen.size;
}

const handlers: Record<string, (x: string) => string> = { up: (x) => x.toUpperCase() };

/** A handler read by name, with `.call`, if the record has it. */
export function handle(kind: string, x: string): string {
  if (Object.hasOwn(handlers, kind) && handlers[kind]) {
    return handlers[kind].call({ kind }, x);
  }
  return x;
}
