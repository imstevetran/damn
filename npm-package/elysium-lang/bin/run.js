// elysium-lang is now damn-lang: these commands run damn-lang's own.
const path = require('path');

module.exports = function run(name) {
  // damn-lang's main file is runtime/index.js; its commands are in bin/.
  const root = path.dirname(path.dirname(require.resolve('damn-lang')));
  require(path.join(root, 'bin', name + '.js'));
};
