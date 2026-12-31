// No `var`: sloppy JavaScript makes it a global.
Solid = function() {
  this.faces = [];
};

Solid.box = function(n) {
  var s = new Solid();
  for (var i = 0; i < n; i++) s.faces.push(new Solid.Point(i, i * 2, i * 3));
  return s;
};

Solid.prototype = {
  count: function() {
    return this.faces.length;
  },
  sum: function() {
    var total = new Solid.Point(0, 0, 0);
    for (var i = 0; i < this.faces.length; i++) total = total.plus(this.faces[i]);
    return total;
  }
};

// A class kept on the export, with its own prototype object.
Solid.Point = function(x, y, z) {
  if (arguments.length == 3) {
    this.x = x; this.y = y; this.z = z;
  } else {
    this.x = x[0]; this.y = x[1]; this.z = x[2];
  }
};

Solid.Point.prototype = {
  plus: function(a) {
    return new Solid.Point(this.x + a.x, this.y + a.y, this.z + a.z);
  },
  text: function() {
    return this.x + ',' + this.y + ',' + this.z;
  }
};

// A function with properties of its own (qrcode.stringToBytes).
var codes = function(s) {
  return codes.bytes(s).join(' ');
};
codes.bytes = function(s) {
  var out = [];
  for (var i = 0; i < s.length; i++) out.push(s.charCodeAt(i) & 0xff);
  return out;
};

var Mask = { A: 0, B: 1, C: 2 };

// A switch on constants, not literals.
Solid.mask = function(m, i, j) {
  switch (m) {
    case Mask.A:
      return (i + j) % 2 == 0;
    case Mask.B:
    case Mask.C:
      return i % 2 == 0;
    default:
      throw new Error('bad mask ' + m);
  }
};

Solid.circle = function(r) {
  return Math.round(Math.PI * r * r * 100) / 100;
};

Solid.bar = function(n) {
  return Array(n + 1).join('#');
};

Solid.codes = codes;

module.exports = Solid;
