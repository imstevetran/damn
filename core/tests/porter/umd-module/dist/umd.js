var shout = function() {
  var shout = function(s) {
    return s.toUpperCase() + '!';
  };
  return shout;
}();

(function (factory) {
  if (typeof define === 'function' && define.amd) {
    define([], factory);
  } else if (typeof exports === 'object') {
    module.exports = factory();
  }
}(function () {
  return shout;
}));
