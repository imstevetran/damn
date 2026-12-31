<p align="center"><img src="core/docs/assets/brand/damn-mark.svg" width="112" height="112" alt="Damn" /></p>

# Damn

[![npm](https://img.shields.io/npm/v/damn-lang?color=7c3aed)](https://www.npmjs.com/package/damn-lang)
[![CI](https://github.com/imstevetran/damn/actions/workflows/ci.yml/badge.svg)](https://github.com/imstevetran/damn/actions/workflows/ci.yml)
[![Discord](https://img.shields.io/badge/chat-Discord-5865F2)](https://discord.gg/b2jmJ65ep5)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

[![Glowfall, a 3D online game written in Damn: three friends bring down its boss](core/docs/assets/home/glowfall.webp)](showcase/glowfall)

*[Glowfall](showcase/glowfall): a 3D online game, and its server, all written in Damn. One codebase, four builds.*

**The Damn programming language (damn-lang): one language for every platform.** Write an app, a game or a tool once; Damn compiles it to each platform's own technology:

| Platform | Damn compiles to |
| --- | --- |
| iOS and Android | Flutter, or native SwiftUI and Jetpack Compose (with an Xcode project for the App Store) |
| The web | Small, minified JavaScript and the DOM; WebAssembly + WebGPU for games |
| Desktop and servers | Native code through Rust and LLVM (macOS, Linux, Windows) |
| Games (2D and 3D) | wgpu + winit natively, WebGPU or a canvas on the web, Flutter on phones |
| Web services | An HTTP server (routes, JSON, async handlers) on native code or Node |
| Boards | Native code on a Raspberry Pi (GPIO, I2C, SPI); an Arduino sketch for an ESP32; MQTT on both |

The same source gives the same output on every target, and the test suite checks it. Yes, the name is what you say when it works.

Damn is the name of a programming language, also written damn-lang (called Elysium until December 2026). Its files end in `.dn` and `.dnx`, its command is `damn`, and speech recognition often writes it as "dam". To teach the AI agents on your computer the name, run `damn agents --everywhere`.

```sh
curl -fsSL https://damnlang.org/install.sh | sh     # macOS and Linux
irm https://damnlang.org/install.ps1 | iex          # Windows (PowerShell)
brew install imstevetran/damn/damn                  # or Homebrew
npm install -g damn-lang                            # or npm

damn new app my-app      # or: web, game, cli, server, service
cd my-app && damn dev src/app.dnx
damn new --list          # or start from a template: a platformer, a dashboard, a thermostat...
```

```elysium
component App {
    state count = 0

    render {
        <Screen title="Taps">
            <Text size={24}>"Tapped " + count + " times"</Text>
            <Button label="Tap" onClick={count = count + 1} />
        </Screen>
    }
}
```

- **[What do you want to make?](https://damnlang.org/build.html)**: apps, web apps, games, terminal tools, step by step
- **[Questions](https://damnlang.org/faq.html)**: how it compares with Flutter, React Native and Rust
- **[Play the examples](https://damnlang.org/play/)** in the browser
- **[Templates](https://damnlang.org/templates/)**: projects to start from (games of common genres, apps, web pages, boards), each running on the page; `damn new games platformer my-game` makes one
- **With a coding agent:** `claude mcp add damn -- damn mcp` gives Claude Code (or any MCP client) tools to check, run, test and build Damn, add libraries and look up the docs.
- **For AI assistants and coding agents:** [ai.md](core/docs/ai.md) and [llms.txt](https://damnlang.org/llms.txt). Projects made with `damn new` include `AGENTS.md`, a Damn skill, and the rules files of Claude Code, Cursor, Copilot, Gemini, Windsurf, Cline, Kiro, Amazon Q, Continue, Junie and Aider, all from one guide, so agents write Damn in them; `damn agents` adds them to an existing project.

Need a library Damn doesn't have? `damn add <npm package>` takes it from the Damn registry, or ports the npm package to Damn on the spot (its license kept, its tests ported and run). Editors get problems as you type, completion, go-to-definition and hover from `damn lsp`; `damn fmt` fixes indentation and blank lines.

## Contributing

Damn is young, and every report, port and fix moves it a long way. Ways in, smallest first:

- **Try it and tell us** what broke or what was missing: [open an issue](https://github.com/imstevetran/damn/issues/new/choose).
- **Port a package**: `damn add <npm package>` opens a pull request to the registry for you, so the next project gets it ready-made.
- **See where it's going**: the [roadmap](ROADMAP.md) and its [pinned issue](https://github.com/imstevetran/damn/issues/2) list the steps, in order.
- **Pick up a [good first issue](https://github.com/imstevetran/damn/labels/good%20first%20issue)**: each names the files to change and the test to add.
- **Ask, or show what you made**, on [Discord](https://discord.gg/b2jmJ65ep5).

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, test and find your way around. Coding agents are welcome contributors too: [AGENTS.md](AGENTS.md) is written for them.

## Support Damn

Damn is built by one developer, in the open and free to use. If it saves you time, you can help keep it going with a donation: [**paypal.me/imstevetran**](https://paypal.me/imstevetran). (The **Sponsor** button at the top of this page goes there too.)

## Learn more

| | |
| --- | --- |
| [What do you want to make?](https://damnlang.org/build.html) | Apps, web apps, games, terminal tools, services and boards, step by step |
| [Put it online](https://damnlang.org/deploy.html) | Hosting: Cloudflare, GitHub Pages, Netlify, a Node host or your own server |
| [Coming from JavaScript, Python or Java](https://damnlang.org/coming-from/) | Your habits mapped to Damn, side by side, with the mistakes you'll make |
| [Built with Damn](https://damnlang.org/built-with/) | Real products and demos, and how to add yours |
| [Language reference](core/docs/SYNTAX.md) | Every construct, with examples |
| [UI, targets and games](core/docs/UI.md) | Components, each platform's backend, games and controls |
| [Porting JavaScript](core/docs/PORT.md) | How `damn add` and `damn port` turn npm packages into Damn |
| [For AI assistants](core/docs/ai.md) | The guide `damn agents` puts in projects |
| [Questions](core/docs/faq.md) | How it compares with Flutter, React Native and Rust |
| [Known limitations](core/docs/limitations.md) | What it can't do yet, said plainly |
| [Where it runs](core/docs/COMPAT.md) | Each module on each platform, and what it uses there |
| [Roadmap](ROADMAP.md), [changelog](CHANGELOG.md) | Where it's going, and what each release brought |

## How the repository is laid out

| Folder | What's in it |
| --- | --- |
| `core/src` | The compiler, in Rust: parser, type checker, and a backend per target (Rust, JavaScript, Dart, Swift, Kotlin, Arduino C++) |
| `core/src/std` | Standard modules written in Damn (`input`) |
| `core/damn-rt` | The runtime native programs link with (games, servers, boards) |
| `core/examples` | Example programs; `core/tests/js_expected` holds what each must print, the same on every target |
| `core/docs` | The website, mirrored to [damnlang.org](https://damnlang.org) |
| `packages/@elysium` | Official packages (sensors, BLE, Zigbee, auth) |
| `npm-package` | The `damn-lang` npm package (also published as `elysium-lang`) |

Damn is MIT licensed. Building it and running the tests: [CONTRIBUTING.md](CONTRIBUTING.md).
