'use strict'

// The first word of a text, or '' when it has none.
const firstWord = (text) => {
  const m = text.match(/[a-z]+/)
  if (m === null) {
    return ''
  }
  return m[0]
}

// What a table (a Map, or anything with has and get) holds for a key.
const lookup = (table, key, fallback) => table.has(key) ? table.get(key) : fallback

module.exports = { firstWord, lookup }
