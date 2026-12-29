# Damn Language — VS Code Extension

Syntax highlighting, snippets, and language support for the [Damn programming language](https://github.com/imstevetran/elysium).

Damn is a human-friendly, AI-compatible language with: ARC memory management, spec-driven development, async/await, parallel blocks, declarative UI components, and more.

## Features

- **Problems as you type**: the extension starts `elysium lsp`, Damn's language server, and marks each mistake where it is (in the code and in the Problems panel), before you save. The setting `elysium.languageServer` turns it off.
- **Completion, go to definition, hover**: a module's functions after `game.`, the program's own names, a function's signature and `///` summary.
- **Syntax highlighting** for `.dn` and `.dnx` files (and `.ely`, `.elyx`: Damn was called Elysium until December 2026)
- **CLI commands** — run, build, check, test, init, install, publish, update (via `Ctrl+Alt+R/B/T` or right-click menu)
- **Code snippets** for common Damn constructs (func, let, var, for, if, class, component, spec, extension, switch, render, etc.)
- **Language configuration**: bracket matching, auto-closing pairs, indentation rules, comment toggling

## Supported Constructs

| Category | Examples |
|----------|---------|
| Keywords | `let`, `var`, `func`, `if`, `else`, `then`, `for`, `in`, `while`, `return`, `match`, `case`, `switch`, `import`, `as`, `class`, `init`, `enum`, `component`, `state`, `render`, `extension`, `async`, `await`, `parallel`, `private`, `lazy`, `stub`, `try`, `catch`, `finally`, `do`, `bc`, `because`, `only`, `unsafe`, `weak`, `unowned` |
| Spec-driven | `spec`, `describe`, `feat`, `it`, `expect`, `todo`, `question`, `bench`, `bm` |
| Types | `Int`, `Float`, `Bool`, `String`, `Char`, `Nil`, `Option`, `Result`, `Array`, `Dict`, `Self` |
| Builtins | `print`, `console`, `fs`, `transport`, `string`, `regex`, `datetime`, `math`, `dict`, `json`, `env`, `http`, `worker` |
| Comments | `//` line, `///` doc, `/* */` block |
| .dnx UI | `component`, `state`, `render`, XML/JSX-like tags, `style`, event handlers |

## CLI Commands

| Command | Keybinding | Description |
|---------|-----------|-------------|
| `Damn: Run active file` | `Ctrl+Alt+R` | Compile and run the current `.dn`/`.dnx` file |
| `Damn: Build active file` | `Ctrl+Alt+B` | Compile to native binary |
| `Damn: Check active file` | | Type-check only |
| `Damn: Run tests` | `Ctrl+Alt+T` | Run all spec tests in the project |
| `Damn: Init Package` | | Create a new package with manifest |
| `Damn: Install Package` | | Install a package from the EPM registry |
| `Damn: Publish Package` | | Publish the current package |
| `Damn: Update Packages` | | Update all installed packages |

Commands are also available via the right-click context menu on `.dn`/`.dnx` files.

## Installation

1. Clone this repo
2. Open the `vscode-elysium` folder in VS Code
3. Press `F5` to launch a new Extension Development Host window
4. Open any `.dn` or `.dnx` file to see syntax highlighting

### Installing from VSIX

```bash
npx @vscode/vsce package
code --install-extension elysium-lang-0.1.0.vsix
```

## Color Theme Mapping

The grammar assigns standard TextMate scopes that integrate with any VS Code color theme:

| Damn construct | TextMate scope |
|-------------------|----------------|
| Control flow | `keyword.control.elysium` |
| Declarations | `keyword.declaration.elysium` |
| Function names | `entity.name.function.elysium` |
| Class/component names | `entity.name.type.class.elysium` |
| Type names | `storage.type.elysium` |
| Builtin functions | `support.function.builtin.elysium` |
| Strings | `string.quoted.double.elysium` |
| Numbers | `constant.numeric.elysium` |
| Comments | `comment.line.elysium` |
| Doc comments | `comment.line.documentation.elysium` |
| XML tags (.dnx) | `meta.tag.elysium` |
