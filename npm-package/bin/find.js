// Finds Damn's compiler (elysium) or package manager (dpm) and runs it.
//
// npm installs the binary for this computer as one of damn-lang's optional
// dependencies (damn-lang-darwin-arm64, damn-lang-linux-x64, ...): npm picks
// the one whose "os" and "cpu" match, so nothing runs at install time.
// Older installs, and installs with optional dependencies turned off, keep
// the binary in this folder instead (`node scripts/install.js` puts it here).

const path = require('path');
const fs = require('fs');
const { spawnSync } = require('child_process');

const PLATFORM_PACKAGES = {
  'darwin arm64': 'damn-lang-darwin-arm64',
  'linux x64': 'damn-lang-linux-x64',
  'linux arm64': 'damn-lang-linux-arm64',
  'win32 x64': 'damn-lang-windows-x64',
};

function binaryPath(label) {
  const file = process.platform === 'win32' ? `${label}.exe` : label;
  const pkg = PLATFORM_PACKAGES[`${process.platform} ${process.arch}`];
  if (pkg) {
    try {
      const dir = path.dirname(require.resolve(`${pkg}/package.json`));
      const p = path.join(dir, 'bin', file);
      if (fs.existsSync(p)) return p;
    } catch (_) {
      // Not installed: look in this folder next.
    }
  }
  const here = path.join(__dirname, file);
  if (fs.existsSync(here)) return here;
  console.error(`Damn's ${label} binary isn't installed for ${process.platform} ${process.arch}.`);
  if (pkg) {
    console.error(`It comes in the package ${pkg}, which npm skipped (optional dependencies turned off?).`);
    console.error(`Install it with: npm install -g ${pkg}`);
  } else {
    console.error('There is no prebuilt binary for this system.');
  }
  console.error(`Or fetch or build it here: node "${path.join(__dirname, '..', 'scripts', 'install.js')}"`);
  process.exit(1);
}

function run(label) {
  const result = spawnSync(binaryPath(label), process.argv.slice(2), { stdio: 'inherit', env: process.env });
  if (result.error) {
    console.error(`Failed to run Damn: ${result.error.message}`);
    process.exit(1);
  }
  process.exit(result.status ?? 0);
}

module.exports = { run, binaryPath, PLATFORM_PACKAGES };
