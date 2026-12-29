// A class with a static and an instance method of the same name, and a static value.
export class Lexer {
  static marks = new Set(['!', '?'])

  constructor (options) {
    this.options = options || { upper: false }
  }

  static lex (src, options) {
    const lexer = new Lexer(options)
    return lexer.lex(src)
  }

  lex (src) {
    const text = this.options.upper ? src.toUpperCase() : src
    return Lexer.marks.has(text[text.length - 1]) ? text : text + '.'
  }
}
