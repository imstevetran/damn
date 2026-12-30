/**
 * Damn Language — VS Code Extension
 *
 * Provides CLI commands (run, build, check, test, init, install, publish, update),
 * syntax highlighting, and problems marked as you type (from `damn lsp`).
 */
const vscode = require('vscode');
const path = require('path');
const cp = require('child_process');
const fs = require('fs');

/**
 * Find the damn binary (or elysium, its old name). Checks, in order:
 *  1. Local node_modules/.bin/damn
 *  2. Global npm prefix
 *  3. PATH
 *  4. Cargo-built binary at core/target/release/damn
 *  5. Cargo-built debug binary
 */
function findBinary() {
  // damn first; elysium is its old name, for an older install.
  for (const name of ['damn', 'elysium']) {
    const found = findNamed(process.platform === 'win32' ? `${name}.exe` : name);
    if (found) return found;
  }
  return 'damn'; // fallback to PATH
}

function findNamed(binName) {

  // 1. Local node_modules
  const local = path.join(vscode.workspace.rootPath || '', 'node_modules', '.bin', binName);
  if (fs.existsSync(local)) return local;

  // 2. Global npm prefix
  try {
    const prefix = cp.execSync('npm prefix -g', { encoding: 'utf8' }).trim();
    const global = path.join(prefix, 'bin', binName);
    if (fs.existsSync(global)) return global;
  } catch (_) {}

  // 3. PATH
  const which = cp.spawnSync('which', [binName], { encoding: 'utf8' });
  if (which.status === 0 && which.stdout.trim()) return which.stdout.trim();

  // 4. Cargo-built release
  const release = path.join(__dirname, '..', '..', 'core', 'target', 'release', binName);
  if (fs.existsSync(release)) return release;

  // 5. Cargo-built debug
  const debug = path.join(__dirname, '..', '..', 'core', 'target', 'debug', binName);
  if (fs.existsSync(debug)) return debug;

  return null;
}

/**
 * Run the damn CLI binary with given args.
 * Shows output in a VS Code terminal.
 */
function runDamn(args) {
  const terminal = vscode.window.createTerminal({
    name: `Damn ${args[0] || ''}`,
    cwd: vscode.workspace.rootPath,
  });
  terminal.show();
  const binary = findBinary();
  terminal.sendText(`${binary} ${args.join(' ')}`);
}

/**
 * Get the active editor's file path.
 */
function getActiveFile() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) {
    vscode.window.showErrorMessage('No active editor — open an .ely or .elyx file first');
    return null;
  }
  return editor.document.fileName;
}

/**
 * Ask the user for a value via input box.
 */
async function promptInput(placeHolder) {
  const result = await vscode.window.showInputBox({ placeHolder });
  return result || '';
}

/** Activate the extension — register all commands. */
function activate(context) {
  // Register commands
  const commands = [
    {
      id: 'damn.run',
      label: 'Damn: Run',
      args: () => {
        const file = getActiveFile();
        if (file) runDamn(['run', file]);
      },
    },
    {
      id: 'damn.build',
      label: 'Damn: Build',
      args: () => {
        const file = getActiveFile();
        if (file) runDamn(['build', file]);
      },
    },
    {
      id: 'damn.check',
      label: 'Damn: Check',
      args: () => {
        const file = getActiveFile();
        if (file) runDamn(['check', file]);
      },
    },
    {
      id: 'damn.test',
      label: 'Damn: Test',
      args: () => runDamn(['test']),
    },
    {
      id: 'damn.init',
      label: 'Damn: Init Package',
      args: async () => {
        const name = await promptInput('Package name (e.g. my-package)');
        if (name) runDamn(['init', name]);
      },
    },
    {
      id: 'damn.install',
      label: 'Damn: Install Package',
      args: async () => {
        const pkg = await promptInput('Package name (e.g. langchain)');
        if (pkg) runDamn(['install', pkg]);
      },
    },
    {
      id: 'damn.publish',
      label: 'Damn: Publish Package',
      args: () => runDamn(['publish']),
    },
    {
      id: 'damn.update',
      label: 'Damn: Update Packages',
      args: () => runDamn(['update']),
    },
  ];

  for (const cmd of commands) {
    const disposable = vscode.commands.registerCommand(cmd.id, cmd.args);
    context.subscriptions.push(disposable);
  }

  // Problems as you type, from the language server.
  // damn.languageServer (elysium.languageServer is its old name, still read).
  const old = vscode.workspace.getConfiguration('elysium').get('languageServer', true);
  if (vscode.workspace.getConfiguration('damn').get('languageServer', old)) {
    context.subscriptions.push(require('./lsp-client').start(findBinary(), context));
  }

  console.log('Damn extension activated');
}

function deactivate() {}

module.exports = { activate, deactivate };
