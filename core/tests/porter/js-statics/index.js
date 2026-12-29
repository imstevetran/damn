import { Lexer } from './lexer.js'

// The class's statics from another module.
export class Marked {
  constructor () {
    this.defaults = { upper: true }
  }

  lexer (src, options) {
    return Lexer.lex(src, options ?? this.defaults)
  }
}

export function run (src, options) {
  return new Marked().lexer(src, options)
}

export function shouts (word) {
  return Lexer.marks.has(word) ? 'mark' : 'word'
}
