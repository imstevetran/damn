/** A character from its code point (past U+FFFF too). */
export function char(code: number): string {
  return String.fromCodePoint(code);
}

/** Whether `word` is in `text` at `at`. */
export function at(text: string, word: string, at: number): boolean {
  return text.startsWith(word, at);
}

export const link = (href: string, title?: string): string =>
  `<a href="${encodeURI(href)}"${title ? ` title="${title}"` : ''}>`;
