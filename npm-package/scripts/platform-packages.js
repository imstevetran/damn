#!/usr/bin/env node
// Makes one npm package per system from the release's binaries, so
// `npm install damn-lang` downloads nothing itself: npm installs the
// package whose "os" and "cpu" match this computer (bin/find.js finds it).
//
//   node scripts/platform-packages.js <folder with the .gz binaries> <out folder>
//
// Each package gets elysium and dpm for its system, at damn-lang's version.

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { PLATFORM_PACKAGES } = require('../bin/find');

const main = require('../package.json');
const TARGETS = {
  'damn-lang-darwin-arm64': 'aarch64-apple-darwin',
  'damn-lang-linux-x64': 'x86_64-unknown-linux-gnu',
  'damn-lang-linux-arm64': 'aarch64-unknown-linux-gnu',
  'damn-lang-windows-x64': 'x86_64-pc-windows-msvc',
};

const [from, out] = process.argv.slice(2);
if (!from || !out) {
  console.error('usage: node scripts/platform-packages.js <binaries folder> <out folder>');
  process.exit(2);
}

for (const [key, name] of Object.entries(PLATFORM_PACKAGES)) {
  const [os, cpu] = key.split(' ');
  const target = TARGETS[name];
  const dir = path.join(out, name);
  fs.mkdirSync(path.join(dir, 'bin'), { recursive: true });
  for (const label of ['elysium', 'dpm']) {
    const gz = path.join(from, `${label}-${main.version}-${target}.gz`);
    const file = os === 'win32' ? `${label}.exe` : label;
    fs.writeFileSync(path.join(dir, 'bin', file), zlib.gunzipSync(fs.readFileSync(gz)), { mode: 0o755 });
  }
  const pkg = {
    name,
    version: main.version,
    description: `Damn's compiler and package manager for ${os} ${cpu}. Install damn-lang, which picks this for you.`,
    homepage: main.homepage,
    repository: main.repository,
    license: main.license,
    author: main.author,
    os: [os],
    cpu: [cpu],
    files: ['bin/', 'README.md', 'LICENSE'],
    publishConfig: { access: 'public' },
  };
  fs.writeFileSync(path.join(dir, 'package.json'), JSON.stringify(pkg, null, 2) + '\n');
  fs.writeFileSync(path.join(dir, 'README.md'), `# ${name}\n\nThe ${os} ${cpu} binaries of [Damn](https://damnlang.org). Don't install this package yourself: \`npm install -g damn-lang\` installs it for you on a ${os} ${cpu} computer.\n`);
  fs.copyFileSync(path.join(__dirname, '..', 'LICENSE'), path.join(dir, 'LICENSE'));
  console.log(`${dir} (${os} ${cpu})`);
}
