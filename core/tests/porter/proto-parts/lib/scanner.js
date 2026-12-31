'use strict'

class Scanner {
  constructor (text) {
    this.text = text
  }

  word (at) {
    const re = /(?<w>[a-z]+)/g
    re.lastIndex = at
    const match = re.exec(this.text)
    return match ? match.groups.w + '@' + match.index : null
  }

  static make (text) {
    return new Scanner(text)
  }
}

module.exports = { Scanner }
