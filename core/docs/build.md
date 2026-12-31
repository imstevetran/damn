# What do you want to make?

Damn is one language for apps, games, web pages and tools. Pick what you
want to make, run one command, and you have a project that already works. The rest is
your fault (in the good way).
The same code then builds for the other platforms when you want them.

First install it (once):

```sh
npm install -g damn-lang
```

Or start further along, from a [template](templates/): a platformer, an
endless runner, a habit tracker, a sales dashboard, a thermostat and more,
each running on that page. `damn new --list` shows them all, and
`damn new games platformer my-game` makes one that passes its specs, with
a README that says where to change what.

## An app for iPhone and Android (and desktop, and the web)

In depth, with a comparison: [Make an app for iPhone and Android](make/mobile-app.html).

```sh
damn new app my-app
cd my-app
damn dev src/app.dnx                    # try it in the browser; it reloads when you save
damn run --target swiftui src/app.dnx   # see it as a native iOS app (needs Xcode)
```

You write screens as components with tags, and the state they keep:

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

**How it reaches each phone.** Choose what suits the app:

- **Flutter**: `damn build --target flutter src/app.dnx -o build/app` gives one Flutter app for iOS, Android, macOS, Windows and Linux. It looks the same everywhere.
- **Native widgets**: `--target swiftui` and `--target compose` use each phone's own toolkit (an iOS toggle, a Material 3 text field). `damn build --target xcode src/app.dnx` writes an Xcode project you can sign and send to the App Store. The Android project opens in Android Studio for Google Play.

Your logic is written once and runs the same on both.

## A web app

In depth, with a comparison: [Make a web app](make/web-app.html).

```sh
damn new web my-site
cd my-site
damn dev src/app.dnx                                        # live reload while you work
damn build --target web --release src/app.dnx -o build/site # the page to upload
```

The build is plain HTML and JavaScript, so it works on any static host
(GitHub Pages, Netlify, Cloudflare Pages, S3): [Put it online](deploy.html)
has the steps for each. It's small: unused code is
left out, it's minified, and parts can load later.

## A game

In depth, with a comparison: [Make a game for every platform](make/game.html).

```sh
damn new game my-game
cd my-game
damn run src/game.dnx   # in a window
damn dev src/game.dnx   # in the browser
```

```elysium
var x = 40.0

func main() {
    game.run("Ball", 480, 320, (dt) -> {
        x = x + 120.0 * dt
        game.clear("#14161f")
        game.circle(x, 160.0, 24.0, "#3a86ff")
        game.text("SCORE 0", 12.0, 12.0, 20.0, "white")
    })
}
```

The `game` module draws shapes, text, pictures, sprite sheets and videos. It
plays sounds and tones, and reads keys, the mouse and every finger on a touch
screen. Menus and scores are components too, drawn by the game
(`game.ui("Menu", x, y)`).

The same game runs:

- natively on macOS, Linux and Windows (wgpu: Metal, Vulkan or DirectX), with `damn build --target windows` from any computer;
- in the browser, on a canvas, or with WebGPU (`--target webgpu`);
- on iPhone and Android, through Flutter (`--target flutter`).

Background work (`spawn`) runs on other threads, and as Web Workers in the
browser. [Play some](https://damnlang.org/play/), including
*Starminer*, which uses all of it.

## A web service or a JSON API

In depth, with a comparison: [Make a web service or a JSON API](make/web-service.html).

```sh
damn new server my-api
cd my-api
damn run src/main.dn              # http://localhost:8080
damn run --target js src/main.dn  # the same on Node
```

A handler is a plain function from a request to a reply, so its specs run
without a server. The same code serves natively or on Node, and the app's
screens are in the same language. To host it: [Put it online](deploy.html).

## A tool for the terminal

In depth: [Make a desktop app or a command-line tool](make/desktop-and-cli.html).

```sh
damn new cli my-tool
cd my-tool
damn run src/main.dn
damn build --release src/main.dn   # one fast native program to share
```

It's compiled to native code through Rust and LLVM, so it starts at once and
needs nothing installed to run. The standard library reads and writes files
(`fs`), makes web requests (`http`), and has strings, regex, dates, JSON,
math and environment variables.

## A Raspberry Pi, an ESP32 or an Arduino

In depth: [Program a Raspberry Pi, an ESP32 or an Arduino](make/boards.html).

```sh
DAMN_GPIO=sim damn run blink.dn                     # no board: each pin change is printed
damn run blink.dn                                      # on a Raspberry Pi: its pins
damn run --target arduino --port /dev/ttyUSB0 blink.dn # an ESP32: built, uploaded, its output shown
```

The `gpio` module is the same on both. A Pi runs the program natively; an
ESP32 runs it as an Arduino sketch (C++) that arduino-cli builds.

## Need a library Damn doesn't have?

```sh
damn add date-fns    # any npm package
```

If the Damn registry has it, it comes from there. If not, the npm package
is ported to Damn on the spot, when its license allows (any open-source
license does). Its license is kept, its tests are ported and run, and it
works on every target, not only in JavaScript. Your coding agent does this
by itself when it needs something.

The port is then shared for review, so the next person gets it ready-made.
Only that package is sent, never your code. Use `--private` or
`"share": false` in `damn.json` to keep ports to yourself.

The registry reviews each pull request by itself (`damn registry
review`): only that package changes, its publisher may publish it, its
tarball holds plain files, its license is open source and the same as npm's,
its code type-checks and its tests pass. It has no hidden characters and no
text that tries to give an AI agent orders, because `damn add` shows what
a package has to the agent that added it. When every check passes, it's
merged. Code that reaches files, the network or the environment waits for a
person.

## Testing

Tests sit next to the code they test, and every target runs them:

```elysium
class Item {
    let name: String
    let done: Bool
}

/// Summary: How many items aren't done yet.
func left(items: [Item]) -> Int {
    items.filter((i) -> !i.done).length
}

spec "the list" {
    it "counts what's left" {
        expect left([Item("a", false), Item("b", true)]) == 1
    }
}
```

Run them with `damn test src/app.dnx`. Add `--target js` or
`--target dart` to run them on those targets.

## Working with an AI assistant

Every project made with `damn new` has an `AGENTS.md` with the whole
guide (the syntax and the mistakes models often make), a Damn skill
for agents that load skills, and each agent's own rules file pointing to
it. Together they tell Codex, Cursor, Claude Code, Copilot, Gemini, Windsurf, Cline, Kiro, Amazon Q, Continue, JetBrains Junie, Zed, Amp and Aider to write Damn. All of them come
from one guide, so they say the same thing. For a project you already
have, run `damn agents` in it: it writes `AGENTS.md` and `CLAUDE.md`, and
brings up to date the other agents' files the project already has
(`damn agents --all` writes every agent's file). Run it again after an
upgrade; what you wrote in them yourself stays.

## When Damn isn't the right choice (yet)

- **A busy production API.** The `server` module runs on one thread (with `async func` handlers taking turns while they wait), so work that keeps the processor busy holds up the rest, and there's no HTTP/2.
- **A board project with many different parts.** `--target arduino` and a Pi have the pins, I2C, SPI, Wi-Fi, `http`, MQTT (with TLS), `json` and the language, but drivers only for a few parts (BME280, SHT31, BH1750, MCP3008, the SSD1306 display): for other parts a program sends the bytes itself.
- **Rich 3D games.** The game module's 3D is simple: shapes and glTF or OBJ models (with pictures on them), a few lights and lamps (coloured if you like), shadows on the ground and animated glTF models (bones and morph targets), but no scene editor, physics or particle systems.
- **A terminal tool with nested subcommands, generated help and shell completion.** `env.flags()` reads options, but there's nothing like cobra or clap built in yet.

For anything else on this page, one Damn project covers every platform. The full list of what's missing is [Known limitations](limitations.md).
