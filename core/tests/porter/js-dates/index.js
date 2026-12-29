'use strict'

// A copy of a date, or a date from a number or text.
function toDate (value) {
  if (value instanceof Date) return new value.constructor(value.getTime())
  return new Date(value)
}

// The date `amount` days later, at the same local time.
function addDays (date, amount) {
  const d = toDate(date)
  if (isNaN(amount)) return new Date(NaN)
  d.setDate(d.getDate() + amount)
  return d
}

// The number of days in the month of a date.
function daysInMonth (date) {
  const d = toDate(date)
  const last = new Date(0)
  last.setFullYear(d.getFullYear(), d.getMonth() + 1, 0)
  last.setHours(0, 0, 0, 0)
  return last.getDate()
}

// Midnight (local) of a date's day.
function startOfDay (date) {
  const d = toDate(date)
  d.setHours(0, 0, 0, 0)
  return d
}

// Whole days between two dates' local days.
function differenceInDays (later, earlier) {
  const a = startOfDay(later)
  const b = startOfDay(earlier)
  const shift = (b.getTimezoneOffset() - a.getTimezoneOffset()) * 60000
  return Math.round((a - b + shift) / 86400000)
}

function isValid (date) {
  return !isNaN(Number(toDate(date)))
}

// A date in UTC, written out.
function utcText (y, m, d) {
  return new Date(Date.UTC(y, m, d)).toISOString()
}

module.exports = { toDate, addDays, daysInMonth, startOfDay, differenceInDays, isValid, utcText }
