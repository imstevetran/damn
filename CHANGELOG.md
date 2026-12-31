# Changelog

## Unreleased

- A guide to putting a site or a service online (damnlang.org/deploy.html, and `damn guide deploy`): Cloudflare, GitHub Pages, Netlify, Node hosts, containers and your own Linux server.
- `server.pass(headers)`: a Cloudflare Worker (`--target worker`) that stands in front of a site lets the site answer, its reply sent on as it comes with these headers added. `http` in a Worker reads the files it was deployed with (`"assets:/about.html"`).
- The package `@damn/agent-pages`: Markdown for AI agents, for any site. A request with `Accept: text/markdown` gets the page as Markdown, and a missing page a 404 that says where to look. damnlang.org uses it.
- Two enums may have a case of the same name (two files' `SlowDown`): each file's bare `SlowDown` is its own. It was the wrong enum's, or a web page that stayed blank. A bare case that could be two enums' is an error that says which to write, and a file imported under a name can write `Goal.SlowDown` for its own enum.
- A parameter or variable may be named `self` (`func twice(self: Int)`): it broke the native build and gave wrong results on the web.
- A background task (`spawn`) has the top-level values of the modules it uses (`plist.parse` in a task failed natively), and in a program without a `func main`, those its function reads.
- `js.get`, `js.set`, `js.keys`, `js.hasKey` and `js.merge` take an object of a class on every target (they failed natively and on Dart).
- `env.flags(["no-open"])` with `--no-open` gives `"no-open": true`, not `"open": false`.
- `tcp.startTls` waits up to 10 seconds for its handshake, whatever the last `tcp.receive` waited (after `receive(conn, 0)` it failed at once natively).
- `websocket.connectLater(url, headers, waitMs, onDone)` connects while the program goes on: a game keeps drawing, and `onDone` gets the socket once it's open or couldn't be. Under it, `tcp.open` and `tcp.opened`. Also, a class's `init` may `return` early on Dart.
- A function, class, enum case or top-level value of the program is the one its name means on every target, whatever built-in one has that name: on JavaScript `round`, `len`, `sum`, `min` and others lost to the built-in ones without a word, and a function named `fetch` or `setTimeout` was the one the runtime called. An enum may have cases `Ok`, `Err`, `Some` and `None`. Nothing at the top of a file can be named `self`, which check now says.
- Natively, functions of number lists run on plain numbers (G156): a function whose parameters, locals and result are `Int`, `Float`, `Bool` or lists of them reads, sets, pushes and loops over the items where they are, with the same checks and messages. A dot product of 1000 items, 10000 times: 9 ms (79 ms before; 20 ms on Node).
- Natively, a list of numbers is kept packed (G157): 8 bytes an item (1 for a `Bool`) instead of 24, with nothing to change in a program.
- `[1, 2.5]` is a `[Float]` on every target: it prints `[1.0, 2.5]` natively and on Dart too.
- A `for` over a list goes over the items there when it starts, on every target, even if its body adds to the list (it never ended on JavaScript, and stopped with an error on Dart).
- Hashes and checksums are quick natively: `hash.sha256` of 16 MB takes 0.8 s and `compress.crc32` 0.05 s in a release build (56 s and 20 s before), since `bits` works in number code. `bits` is quicker on JavaScript too, for numbers up to 2^32. New: `hash.sha256File(path)`, for a file of any size.
- `plist.parse` reads a document in one pass: 80 KB of `<data>` takes 22 ms natively (8.9 s before).
- Natively, filling and reading a record or a `dict` of many keys, and parsing JSON with one, no longer slows down with each key: 20,000 keys take 11 ms in a record and 12 ms in a `dict` (531 ms and 1.3 s before).

## 0.7.2

- A site in several languages downloads only the reader's: a release web build puts each language but the default in its own file (`text-es.js`), so `app.js` no longer carries them all. A site in 11 languages went from 1.46 MB to 0.39 MB, compressed.
- Fixed: a server on a taken port running on (with timers or schedules) and serving nobody; stopping `damn run` leaving its program running; a game on Android closing at its first sound where the device has no usable sound output.
- WebGPU builds use wasm-bindgen 0.2.131: `cargo install wasm-bindgen-cli --version 0.2.131 --force` (the build says so when the tool is another version).
- The libraries the runtimes stand on are up to date: fancy-regex, pollster, sha2, hmac, pbkdf2, md-5 and dirs.

## 0.7.1

- `damn bug`, for when Damn itself is wrong: `damn bug new repro.dn --expect "..."` keeps a small program that shows it, with what it should print, and writes the issue to file; `// damn-bug: <id>` marks a workaround; `damn bug check` runs the kept programs on each new Damn and names the workarounds to take out; `damn bug contribute` gives the steps to fix it in Damn. The MCP server has it as `damn_bug`, and the agent guide teaches the whole loop.
- The last of the old name goes: the MCP tools are `damn_check`, `damn_run` and so on, saved data uses `damn:` keys and `Damn` folders, and code in hovers and guides is tagged `damn`.
- `npm install -g damn-lang` runs nothing at install time: the compiler for your computer comes as its own package (`damn-lang-darwin-arm64`, `damn-lang-linux-x64`, `damn-lang-linux-arm64` or `damn-lang-windows-x64`), which npm picks by itself. It works with `--ignore-scripts`, and security scanners no longer flag the package for downloading at install.
- Import names belong to the file that writes them: two files can each import their own file under the same name, a lambda parameter isn't taken for an alias of another file, and two files' `private let`s of one name are two values.
- `"storagePrefix"` in damn.json: what a page's storage keys start with (`""` uses the keys an older site already keeps in localStorage).
- 3D on phones (Flutter) is several times faster: a flat mesh is lit once, spheres are cached and simpler when small, and faces are lit once.
- Code on the site's Markdown pages (the guides for Python, JavaScript and Java developers, the recipes) is coloured.
- `http` natively and on Dart keeps addresses and headers off curl's command line, where a token in one showed in the computer's list of running programs.
- An `async func` called without `await` runs alongside its caller natively, as it does on the web, and a program on any target finishes such calls before it ends.
- `damn run game.dnx` runs a game natively when its file opens a game's window and has no component of its own (it went to Flutter), and a program's own function named like a built-in one (`some`, `not`, `unique`) is the one its calls reach.
- 3D in Flutter apps draws about three to six times as fast: what's off the screen is left out before it's lit, and each triangle takes far less memory.
- `game.project(x, y, z)` says where a place in 3D is on the screen, for names and damage numbers over characters.
- `websocket` works in Flutter apps, phones included (`ws://` and `wss://`), connecting while the app goes on; and an app that goes online gets Android's internet permission in release builds and a Mac app's.
- `process.run` keeps to its time limit when the program it ran leaves another one running, and that program sees what `env.set` set.
- Fixed: a class field whose default makes another class, from another file; a web page's `func main` working out its variables before the lines above them; a class field named `wait`; a local named like a module (`let ease = 0.5`) hiding the module in other functions; `if x == nil { x = make() }` leaving `x` still maybe nil; an `if` on an operator's right side (`n >= if big { 2 } else { 9 }`); `game.preload` not loading sounds; a project's `assets` folder (where `damn new game` makes it) not found from a program in `src`; flat rings over the ground vanishing in phone 3D; lamps cutting every box into a fine grid on phones (a frame of 415 ms is 5 ms); `game.gpu()` inside a running Flutter game; Flutter games that read controllers start (no white screen); a local in a block or match arm hides a function of its name.

## 0.7.0

**Elysium is now Damn.** The language, its files, its command and its site take the new name: `.dn` and `.dnx` files, `damn.json`, the `damn` command, `damn_modules/`, `DAMN_*` settings, the `damn-lang` npm package and https://damnlang.org. Everything of the old name keeps working: `.ely`/`.elyx` files, `elysium.json`, the `elysium` command, `ELYSIUM_*` settings and `npm install -g elysium-lang`, which gets the same releases.

**Install:** `npm install -g damn-lang`, then `damn new app my-app`.

### The new name
- Files and projects: `.dn` for logic, `.dnx` for UI, `damn.json`; an import of `./x` finds `x.dn` or `x.ely`.
- `damn agents` replaces the guide Elysium wrote (no second copy), refreshes only the agent files a project has (`--all` writes them all), and `.mcp.json` runs `damn mcp`.
- Built programs read `DAMN_*` settings on native, Node and Dart.
- A new logo, animated on the site.
- The Rust crates are `damn`, `damn-rt` and `damn-web`; the repository is github.com/imstevetran/damn (the old address sends you on).

### New
- **Several languages:** the `locale` module (messages, plurals, numbers, money and dates the way each language writes them), a web page for each language with links between them, and each region's formats.
- **Pages for search engines:** head tags per page, the site-root files (`robots.txt`, a sitemap, `_redirects`), and splash pages that tell crawlers the screen they move on to.
- **React components from npm in web apps** (RFC 0005): `damn add` and `damn compat` handle React packages.
- **Windows of an app:** `screen.openWindow`, popups that report back, messages between tabs, and `<Float>`.
- **Files:** a picker, the camera, drop and paste; HTTP with bytes, multipart, and downloads and uploads that resume; `screen.capture` and printing.
- **Pictures:** read PNG and JPEG, change them, save them.
- **Devices and networks:** serial ports (also on an ESP32), MIDI, radio receivers, Unix sockets, TLS on an open connection, RSA keys and certificates, `crypto.randomBytes`.
- **Services:** `--target worker` (a server as a Cloudflare Worker), `server.page`, `app.onError`.
- **Sign-in** through the browser on computers and Node, and the system's sign-in sheet on phones.

### Porting npm packages
- TypeScript, packages that ship only a built bundle, ES classes and classes that extend classes, JavaScript written before classes, `this` in plain functions, class statics, and methods and constructors with `...rest`.
- Ported code gets JavaScript's `Date`, exactly, on every target.
- Packages' own tests port from mocha, tap and chai, including tests written as tables.
- Now ported: date-fns, semver, nanoid, papaparse, and marked's tokenizer, lexer and parser.

### Faster
- Quicker native code for loops, lists of numbers and fields; quicker JavaScript and Dart where the types are known.
- `damn impact` runs only the tests a change touches; the test suite runs its programs side by side.

## 0.6.0

Apps get real pages: screens with addresses and a router, the look of a designed site (type, shadows, gradients, Svg, themes and style sheets), forms, sheets and a template gallery. Data gets SQLite, PostgreSQL, big numbers, gzip and caching. 3D gets a modern renderer.

**Install:** `npm install -g elysium-lang`, then `elysium new app my-app`, or start from the gallery: `elysium new games platformer my-game`.

### New
- **Screens with addresses:** `nav.go`, `<Link>`, `nav.back()`, `nav.match`, `nav.query()` and `nav.leave(url)`. The browser's back button, reloads and real paths (`"ui": {"browser": {"paths": true}}`) all work, as do sections of a screen (`anchor`, `nav.scrollTo`).
- **A router:** `<Router>` holding `<Route path="/house/:id">` views, with the path's parts in `nav.params()`, nested routes and a not-found route. On servers, a route table: `server.listen(port, {"GET /users/:id": showUser})`, with 404 and 405.
- **Addresses encoded for you:** what goes into an address is encoded and what's read from one is decoded, once. A query can be a record (`nav.go("/search", {"q": "salt & pepper"})`), and the `url` module builds and reads any address.
- **The look of a designed page:**
  - type: weights, fonts, font files, letter spacing, line height and tabular figures;
  - rounded corners, borders, soft and inset shadows, gradients and dot backgrounds;
  - hover colours, focus rings, cursors, and motion (`transition`, `animate`, the `ease` module);
  - Svg icons and drawings, with several paths, dashes, and a stretch to the parent's width.
- **Themes and style sheets:** colours by role, a font and corners for the whole app, a dark theme, and CSS, SCSS, Sass and Less imported as view props.
- **Layout:** `align`, `justify`, `grow`, `wrap`, `Grid`, minimum and maximum sizes, padding by side, pinned Stack children, and `onLayout`.
- **Components:** `children: Views`, and props that may be left out.
- **Forms:** `<Form>` with labels, errors and hints under fields. Buttons and cards can hold views, and there's a `Picker`.
- **Bottom sheets:** `<Sheet>`, a panel opened by a tap or a drag.
- **Splashes and first draws:** a web page shows the app's first draw before its code loads. `timer.after`, `timer.every` and `onAppear` time a splash.
- **Screen readers:** headings, descriptions and states.
- **A template gallery:** `elysium new <category> <template> <name>` gives 12 starters across games, apps, web and boards (docs/templates/).
- **Data:**
  - `sql`: SQLite and PostgreSQL, with a query builder and migrations;
  - `big`: whole numbers of any size and exact decimals;
  - `compress`: gzip, zlib and DEFLATE;
  - `memcache` and `tcp`;
  - `storage`: text kept between visits;
  - files of bytes, and pictures made in code (`image`).
- **Games:** `<Game>` puts a game in a box of a page. Games can fill the screen, use the app's theme, set cursors and fonts, give a snapshot, and accept dropped files. Game windows have an inspector.
- **3D:**
  - materials with pictures, roughness, metal, relief and glow;
  - spot lights and lamps that cast shadows, cascades, bounced light, and light from the sky;
  - fog and volumetric fog, bloom, tonemapping, colour grading, decals and glass;
  - reflections, mipmaps, smooth edges, a painted sky, viewports, and meshes made in code.
- **Boards:** drivers for the MPU6050, INA219, ADS1115, AHT20 and VL53L0X, a CRSF parser for RC receivers, and `gpio.simulate`.
- **Porting:** Python packages (`elysium add pypi:...`), and much more JavaScript.
- **`--target rust`:** a program as a Cargo crate that Rust code depends on.
- **`elysium compat`:** which platforms a program runs on.

### Changed
- **Macs: Apple silicon only.** Intel Macs aren't supported any more: there's no Intel download, and CI tests on Apple silicon.
- `if` with `nil` on one side is an optional (`T?`). A hint can be a `String?`, and nil shows nothing.
- A page redraws when an async function goes on after an `await`.
- A record with a `status` of its own is sent as JSON; only `{status, headers, body}` is a reply.
- `server.listen` answers only this computer unless told otherwise.
- Security scanning in CI, with pinned Actions, and CI on Windows and Intel Macs.

## 0.5.0

Apps fit the screen they're on, schedules run at a time of day, game controllers work everywhere, and native programs are much faster.

**Install:** `npm install -g elysium-lang`, then `elysium new app my-app`.

### New
- **Layouts that fit the screen:** `screen.width()`, `screen.height()` and `screen.size()` (`"phone"`, `"tablet"` or `"desktop"`). A component draws again, keeping its state, when the window resizes or the phone turns.
- **The screen's shape:** `screen.orientation()`, `screen.safeArea()` (the notch and the home bar), `screen.keyboardHeight()` and `screen.fold()`. `screen.fold()` covers foldable phones: open, half open or closed, the hinge angle where the phone reports it, and where the fold lines are. Works on Android, iOS, Flutter and the web.
- **Controls:** the `input` module covers keyboards, mice, game controllers and joysticks, each an `InputDevice`. Name actions instead of keys, bind combinations (`"Ctrl+S"`) and sequences (`"Down, Right, pad:A"`), and let players remap them. Specs can simulate presses.
- **Hardware needs:** a `hardware` kind lists its figures with units. `needs` marks a function that can't run without it, and `when has` checks the device it runs on. `elysium hardware <device>` shows a device's profile.
- **Schedules at a clock time:** `"daily at 08:00"`, `"at 9 pm"`, `"every monday at 9:00"`, `"weekdays at 6pm"` and cron now run at that time of day (#6). `datetime.nextRun(schedule, from)` says when one runs next.
- **Benchmarks:** `benchmarks/` can be rerun with one command, and a CI job fails on a slowdown against main.
- **Web 3D on the GPU:** pages draw 3D with WebGL2 where the browser has it, about twice as fast, and a canvas where it doesn't. WebGPU pages are sharp on phones, and taps land where the finger is.

### Changed
- **Native programs are much faster:**
  - numbers and conditions are plain machine values;
  - reading a character no longer copies the string;
  - JSON is written in one buffer.
  - Native is now the fastest target on the benchmark loop.
- **Crashes name the Elysium line** on native, Dart and Node.
- **`elysium check` finds more:**
  - a missing return;
  - a name defined twice;
  - a type that doesn't exist;
  - a wrong argument;
  - arithmetic on something that isn't a number.
- **`?? b`** takes an optional `b`.
- **`elysium dev`** keeps dicts, sets and class instances across a reload.
- **Debug and release builds:** a build is a debug build unless `--release`, on every target. `build.debug` tells the program which it is.
- **Numbers on the web:** views show Floats as `3.0`, as every other target does.
- **Dart:** `process.run`'s time limit now works on Dart on macOS and Linux (#3); Windows still has none.
- **Docs:**
  - Known limitations, said plainly;
  - a guide to how the compiler works;
  - SECURITY.md, GOVERNANCE.md and an RFC process.

## 0.4.0

The first release since May: Elysium now makes servers, 3D games and board
programs, ports npm packages on the spot, and has editor support.

**Install:** `npm install -g elysium-lang`, then `elysium new app my-app` (or `web`, `game`, `cli`, `server`, `service`). Without Rust installed, `elysium run` runs your program on Node; install Rust (https://rustup.rs) for native builds.

### New
- **Libraries:** `elysium add <npm package>` takes a package from the Elysium registry, or ports it from npm on the spot (license kept, its tests ported and run) and shares the port for review. `elysium publish` sends a package of your own to the registry.
- **Editors:** `elysium lsp`, a language server: problems as you type, completion, go to definition, hover, formatting. The VS Code extension uses it. `elysium fmt` lays code out (`--check` for CI).
- **Web services:** `server.listen` with routes, JSON, HTML, async handlers; TLS.
- **Games:** 3D (camera, lights, lamps, cubes, spheres, planes, OBJ and glTF models with animation, soft shadows), sprites, sound, `game.ui` menus; WebGPU on the web.
- **Boards:** Raspberry Pi (GPIO, I2C, SPI) and ESP32 through Arduino (`--target arduino`); MQTT with QoS 0, 1 and 2 and TLS; drivers for BME280, SHT31, BH1750, MCP3008 and SSD1306.
- **Phones:** native SwiftUI and Jetpack Compose (`--target swiftui`, `--target compose`), and an Xcode project for the App Store (`--target xcode`).
- **Web apps:** `elysium dev` (rebuild and reload on save), components loaded lazily, tree shaking and minifying; `--release` obfuscates where the target can.
- **Coding agents:** `elysium mcp`, an MCP server (check, run, test, build, add packages, look things up, draw diagrams); `elysium new` sets it up for Claude Code and Cursor, and writes AGENTS.md.
- **Background services:** `elysium new service`: jobs on a schedule (`schedule "every 10 seconds" func job()`) with a health check, on Node, native and Dart. `process.run` runs another program with a time limit.
- **Diagrams:** `elysium diagram flow|calls|modules|data|infra` draws a function's flow chart, the call graph, the module chart, a UML class diagram, or what the program runs and talks to, as Mermaid, Markdown or a page.
- **The language:** `??` and nil checks, a typed standard library, `bits`, `env.flags()`, `datetime.nowMs()`, module variables; `spec` tests run on every target.

### Changed
- `elysium port` handles much more of JavaScript and TypeScript.
- Windows builds and runs everything the other systems do; macOS is tested on every push.
