(function (root, factory) {
  if (typeof define === 'function' && define.amd) { define([], factory) }
  else if (typeof module === 'object' && typeof exports !== 'undefined') { module.exports = factory() }
  else { root.Wrapped = factory() }
}(this, function wrappedFactory () {
  function source () { return wrappedFactory.toString() }
  var Wrapped = {}
  Wrapped.wrap = function (s) { return '<' + s + '>' }
  Wrapped.source = source
  return Wrapped
}))
