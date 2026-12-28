# Elysium

**One programming language for every platform.** Write an app, a game, a
command-line tool or a web service once in Elysium, and compile it to native
code (through Rust and LLVM), the web (JavaScript, or WebAssembly with
WebGPU), Flutter, native SwiftUI and Jetpack Compose, or an ESP32. The same
source gives the same output on every target.

- Website and docs: https://elysiumlang.github.io
- Try the examples in your browser: https://elysiumlang.github.io/play/
- Source: https://github.com/imstevetran/elysium
- For AI assistants: https://elysiumlang.github.io/llms.txt

## Quick start

```bash
npm install -g elysium-lang

elysium new app my-app        # or: web, game, cli, server, service
elysium run app.ely           # compile natively and run (on Node without Rust)
elysium dev app.elyx          # a web app, rebuilt and reloaded on save
elysium build --target flutter app.elyx -o app/   # iOS, Android and desktop
elysium test app.ely          # run the file's spec blocks
```

A component (`counter.elyx`):

```elysium
component Counter {
    state count = 0

    render {
        <Column spacing={8}>
            <Text>"Count: " + count</Text>
            <Button label="Increment" onClick={count = count + 1} />
        </Column>
    }
}
```

When a project needs a library Elysium doesn't have, `elysium add <npm package>`
ports it to Elysium on the spot (when its license allows).

## Usage as a Library

```javascript
const elysium = require('elysium-lang');

// Automatic Reference Counting
const ref = new elysium.Ref({ x: 42 });
console.log(ref.borrow()); // { x: 42 }

// Async task scheduler
const scheduler = new elysium.Scheduler(4);
scheduler.spawn(() => console.log('Hello from Elysium!'));

// Message channels
const chan = new elysium.Channel({ capacity: 10 });
chan.send('hello');
chan.receive().then(console.log); // 'hello'

// Virtual DOM diffing
const { View, diff } = elysium;
const oldViews = [View.text('hello')];
const newViews = [View.text('world')];
const patches = diff(oldViews, newViews);
```

## Commands

| Command | Description |
|---------|-------------|
| `elysium` or `ely` | CLI commands — `ely` is a shorter alias |
| `elysium build <file>` | Compile to native binary |
| `elysium run <file>` | Compile and run |
| `elysium check <file>` | Type-check only |
| `elysium highlight <file>` | Syntax highlighting (ANSI/HTML) |
| `elysium lint <file>` | Lint source code |
| `elysium doc <file>` | Generate Markdown documentation |
| `elysium dep-graph <file>` | Generate dependency graph (DOT/JSON) |
| `elysium gen-test <file>` | Generate test stubs |
| `elysium repl` | Interactive REPL |

## Runtime API

The runtime provides four modules mirroring the Rust `elysium-rt` crate:

- **arc** — Reference counting (`Ref`, `Weak`, `Unowned`)
- **task** — Async scheduler (`Scheduler`, `Task`)
- **channel** — Message passing (`Channel`)
- **ui** — Virtual DOM with diffing (`View`, `Style`, `ComponentState`, `diff`)

## License

MIT
