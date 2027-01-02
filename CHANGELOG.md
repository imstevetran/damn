# Changelog

## Unreleased

- A `<Game>` view on a web page fetches a file of the assets when it's first drawn, asked for (`game.loaded`) or preloaded. It fetched the whole folder before its first picture from the graphics chip, and gave the sounds to the renderer too (issue 62).
- A frame with more than 256 MB of 3D corners draws, up to what the graphics chip allows, and past that it says so and draws what fits. It ended the game (issue 44).
- `game.sound` takes `"side"`, from -1 (left) to 1 (right), and its handle's `side(to, seconds)` moves the sound across. Many sounds at once are turned down together where they'd be cut off and crackle (not on Android, whose own mixer adds them up), and an option `game.sound` doesn't have is named in the console (issue 63).
- `game.focus(from, to, strength)` keeps the 3D between two distances sharp and softens the rest, and `game.motionBlur(strength)` blurs along the camera's movement, with `game.moving` for what moves by itself. Natively and on WebGPU (issue 46).
- `game.card` stands one cell of a sheet in 3D, turned to the camera and cut out at its edges (trees and people, many at once), and `game.puff` draws one with soft edges (dust, smoke) after everything solid, the farthest first. `"shadow": false` in a `game.material` makes what it's on throw no shadow (issue 45).
- Builds at the same time no longer take files from each other in the build cache: a cleanup waits until nobody builds, each version of Damn has its own file names, and a file that went missing anyway is made again and named as that, not as a bug in the program (issue 65).
- **Changed:** `damn build --release --target web` ends with an error when a `<Game>` view's WebGPU renderer should have been built (Rust and wasm-bindgen are here) and wasn't. It shipped the 2D canvas with a note that was easy to miss (issue 65).
- **Changed:** a `damn.json` that can't be read (a comma too many, a word a setting doesn't know) is a problem for `damn check`, with its line, and ends a `--release` build. Both went on without the project's settings.
- `"orientation": "landscape"` in `damn.json` (or `"portrait"`) keeps an app or a game that way on iPhone, iPad and Android, and in an installed web app (issue 60).
- Models are kept on the graphics chip, natively and on WebGPU: `game.model` only says where the next copy goes, how it's turned, how big and in what colour, and its shadow comes with it. Every corner was sent again each frame. 700 copies of a 1,500-triangle model ended the program; on a busy Mac they now take about 5 ms a frame (issue 44).
- A posed model (`game.pose`) is kept there too: a frame sends only its bones, once for all the copies at the same moment of the same animation. 700 walking figures of 1,500 triangles, each at its own moment, take the processor about 6 ms a frame; 50 took about 4 ms before. A model with morph targets is still worked out on the processor (issue 44).
- `http` calls that wait, on Node, go through one thread that's kept, and use a server's connection again: 50 calls to a server on the same computer took 4.6 s and take 0.15 s. Each started a Node process (issue 56).
- In a `Stack` on a web page, a later view is drawn over an earlier one, pinned or not (issue 57).
- **Changed:** importing a file no longer runs its `func main()`, so a file can be a tool and a library. It ran when the file had no other top-level code (issue 52).
- A program's own function named `wait`, `seal`, `todo` or `question` is called at the start of a line too. The language's own statement ran there, without a word (issue 51).
- A class, a function or a variable may have the name of an enum's case (`class River` and `enum Ground { Plain, River }`): the web page or Dart program didn't start, and natively a call to such a function gave the case. `Ground.River` is the case, and a bare `River` is the other.
- In a class's methods its own fields come before a module another file imports by that name, and so do a component's props and state: `view.get("a")` of a field `view` called the function of a module some file imports `as view`. So `url.make` and `websocket` go together in one program (issue 64).
- Checking a large program (`damn check src`) is much faster, and a build's check gains too.

## 0.8.1

- A release build for the web keeps every assignment. `second = second || x` followed by `first = first || second` became one line, and `second` stayed as it was once `first` was true; the same happened with `&&` and `??`, and could leave out a call. Earlier versions have it too, so build your release again. The tests now compare hundreds of random programs with their minified code.
- **Changed:** `damn test <folder>` runs the specs of every file below the folder, as `damn check` does; it took only the files right in it. When no spec was found it says so and ends with an error code. It said ALL TESTS PASSED, so a script could look green without one test having run.
- A game drawn by the graphics chip (natively, on WebGPU) reads JPEG pictures, baseline and progressive, and photos show upright. Only PNG worked, and a `<Game>` view stopped at the first JPEG. On a web page it reads WebP and GIF as well.
- A game's picture that can't be read is named once in the console, and the frame draws on without it, as on a 2D canvas. It ended the game.
- A `<Game>` view goes back to its 2D canvas when the WebGPU renderer itself gives an error, as it did before 0.8.0. An error in the program still stops the view and reaches `app.onError`.

## 0.8.0

- **Changed:** a class takes its values in the order its fields are written. A field with a value of its own used to move after the others, so `class P { let a: Int = 1  let b: Int }` read `P(5, 7)` as b = 5, a = 7. `P(7)` still gives only `b`; something between the two is an error.
- **Changed:** a server no longer sends an error's own words to the client: the reply is a plain `500`. `server.listen({"port": 8080, "onError": (req, e) -> ...}, handle)` gives the reply yourself, and `app.onError` is told of a handler's errors otherwise.
- **Changed:** importing a file both with and without `as` is an error when it has a variable, a class or an enum: it was quietly two copies, each with its own.
- **Changed:** `string.toInt` and `string.toFloat` read the whole text, and give nil for `"12abc"`; `string.toInt("1.5")` is nil. Use `js.parseInt` and `js.parseFloat` for a number at the start of a text.
- `db.transaction` undoes its changes when its work throws or fails a check, and passes the error on. The transaction stayed open, so every later one failed.
- `try { ... } finally { ... }` without a `catch`: it tidies up and passes on what's thrown.
- A `match` is a value anywhere: `let x = match t { ... }`, `return match t { ... }`, an argument.
- A case in a `match` may be written with its enum: `case Troop.Horse`, `case types.Troop.Horse`.
- `while x != nil { ... }`: inside, `x` isn't optional.
- A generic function whose `match` has an arm that throws takes the type of the other arms.
- `json.stringify` of an enum's value says the enum's own name, not the name its file was imported as, and has its fields, the same on every target.
- `a?.b` reads on only when `a` is there: it's nil otherwise, and the rest of the chain isn't run, so `find(id)?.name ?? "none"` gives the default. It ended the function with nil before, without a word.
- A `?` that would end a function with nil or an error it doesn't say it gives (`func name() -> String`) is an error.
- A name a file gives an import no longer hides a variable of that name in the files that import it.
- `http.fetch("GET", url, "")` works on Node: an empty body is no body.
- A component on one line: `component App { render { <Text>"hi"</Text> } }`.
- Phones' 3D: big rounded shapes cost far less. Faces that can't show are left out before they're cut up, and a distant sphere is cut into longer pieces (six hills 75 m away: 1,356 triangles instead of 17,519).
- `<Picker size={24}>` sets the size of its text and its label, in apps and in game menus.
- `<Image fit="cover">` fills its box and cuts what's over; `"contain"` shows all of it and is the usual now on every target (a web page stretched it before; `"fill"` still does).
- `game.sprite` takes a colour last, which multiplies the picture: one sheet for two teams.
- `game.sound` and `game.tone` play from a button's click on a web page with no game on it.
- An error in a game's `onFrame` reaches `app.onError` on the web and in Flutter apps, and says its file and line (on a web page, in a debug build).
- On a web page with pictures or other assets, a `<Game>`, a domain lock or language files, an error's line (in the inspector, in `app.onError` and in the browser's own tools) was one or more statements off: fixed.
- Fading a sprite with a white, see-through colour no longer costs a colour filter in Flutter apps.
- In a project, `damn run`, `damn build` and `damn dev` need no file: they take the entry in damn.json.
- A sprite cut from a sheet no longer shows a line of the picture beside it at its edges, when it's drawn smooth or turned.
- A class's method no longer stands in for another file's variable or function of its name, or for another class's method, when types are checked (`can't assign Nil to `answer``, with a variable `answer` and a class that has an `answer()`).
- A `<Game>` inside an app sees each finger on the web too (`game.touches()`, `game.touchX(i)`), so it can be pinched.
- `game.sprite` takes an angle after its colour (radians, about its middle), and `game.blend("add")` adds the light of what's drawn to what's there (fire, glow), on every target.
- `game.filtering("smooth")` blends 2D pictures too when they're scaled (`"pixel"`, the default, keeps them crisp), `game.unload(name)` lets go of a picture, and a width or height below zero mirrors a `game.sprite`, on every target.
- A panic in an `async func` called without `await` reaches `app.onError`, and the program goes on, on Node and Dart as it did natively.
- A function may be named `only`.
- `sql` keeps its statements prepared (the last 200 of each open database), so the same query run again is faster: about five times on Node, and by a third on Dart. (On Node 22, a `SELECT *` isn't kept.)
- A `match` arm may give a record: `case 1 => {"why": "one"}`.

## 0.7.5

- Many more npm packages port with `damn add`: lodash, ramda, dayjs, qs, query-string, mustache, fuse.js, deepmerge, eventemitter3, fast-xml-parser, uuid, js-yaml, validator, he, clsx, picocolors and others, each compared with the original on Node on the JavaScript, native and Dart targets.
- Function parameters take default values: `func pad(text: String, width: Int = 8)`. A default is a value written out (a number, text, true or false, nil, or a list or record of those). Async functions take them too.
- **Ports that gave a wrong answer without saying so** are fixed: `===` on two lists or records said they were the same when only their contents were, a name inside a function that was also a module's name meant the module, and code such as `[i++, i++]` ran in another order. A package ported by 0.7.4 or earlier is worth adding again: `damn add <name> --force`. A package's main file was ported twice, with two copies of its classes, on Windows or through a symlink.
- Ported code has more of JavaScript's own ways: what's put on a prototype later, `valueOf`, functions with fields, classes handed on with their statics, `arguments` and any number of arguments, `structuredClone`, `Symbol`, and the methods `normalize`, `with`, `toSpliced`, `toSorted` and `copyWithin`.
- The `unicode` module: `unicode.normalize(text, "NFC")` gives a text's normal forms, and `unicode.plain(text)` takes its accents off.
- `env.terminal()` says whether what the program prints goes to a terminal, so colours show there and not in a file.
- `match` takes negative numbers (`case -1`).
- JSON writes a list's empty places as `null` and a date as its text, as JavaScript does, and a record's fields keep the same order on every target.
- `damn add` sees what the Damn registry has now. It kept the copy from the first time it was used, so packages added to the registry since were ported again on each computer.
- `damn install` gets a project's packages again on another computer, each from where it came from and in the version `damn.lock` has. It only worked for packages from git.
- `damn add date-fns@4.4.0` and `damn add date-fns@^4` take that version from the registry, or port it from npm when the registry doesn't have it. The version was ignored when the registry had any.
- damn.json says where a package came from: `^4.4.0` is the Damn registry's, `npm:ms@2.1.3` and `pypi:inflection@0.5.1` are ported from there, and `file:../my-lib` is a folder. So your own `my-lib` is never mistaken for someone else's package with that name.

## 0.7.4

- iPhone and Mac apps in SwiftUI build on slower Macs: one line of `onScroll` was more than Swift would work out there ("unable to type-check this expression in reasonable time").
- Ported JavaScript that reads a text as a number (`Number("１２")`) no longer stops a native program when the text starts with a character outside ASCII.
- The web inspector keeps a long value open when the page redraws at the moment it's opened.
- On Windows, `damn add` and `damn port` write a package's files and folders with `/`, as `#path:` takes them.
- `damn install` and `dpm` write `damn.lock` and install into `damn_modules`, and `dpm`'s tree-shaking reads `.dn` and `.dnx` files. They still used the old names.
- `damn add github:owner/repo` and `damn add git+https://host/owner/repo` (also `git@host:…`, and `#branch`, `#tag` or `#commit`) add a package from a git repository, a private one too, with the sign-in git already has. Damn never asks for a token or keeps one. `#path:packages/name` takes one package of a repository with several, and what it needs from the others. A package whose built files aren't in the repository (`dist/`) is ported from its source (`src/index.ts`).
- A package's async functions port as `async func`s, with `await` and `fetch`: `await poster.post(url, token, body)`. What can't be ported yet (`Promise.all`, `.then`) throws and says so, as all async code did.
- `damn add` ports `Object.entries`, `Object.values` and `Object.fromEntries`, a lambda that takes a pattern (`([key, value]) => ...`, `({ n }) => ...`), and a call of a chosen function (`(options.format ?? format)(x)`).
- A command whose output is cut short (`damn hardware | head -1`) ends quietly instead of with a panic.
- damn.json records the git repository a package came from (`"my-lib": "github:me/my-lib#main"`), and `damn install` fetches it again. `damn update` leaves those packages alone.
- On Dart, a request with a body in an `async func` says its length, as on the other targets. Some servers refused it without.
- `damn add --private` takes your own package without a license (or `UNLICENSED`), for that project only. Packages from a git repository or a folder are never shared for review, and an npm package only if the public npm has it.
- `files.pick` gives each file's `path` on a computer, and `"read": false` leaves its bytes out, so an app can open a recording of many gigabytes. In a Mac app its panel now shows only what `"accept"` takes.
- `onDrop` works in Mac apps (`--target swiftui-macos`): files dragged from Finder onto a view, with their paths. `readFiles={false}` on a view leaves the bytes out.
- `strike={true}` on a `Span` or a `Text` crosses it out, on every target.
- `env.resource("tool.py")` gives the full path of a file in the program's `assets` folder, in a Mac app too, and `fs.readFile("assets/a.txt")` reads the copy an app carries.
- `files.reveal(path)` shows a file in Finder, Explorer or the file manager.
- `onClick` on a `Span`: a word inside a line of text answers a click, on every target.
- Mac and iPhone apps in SwiftUI: children with `grow` share the room as on the web, so long text in one wraps and a `ScrollView` scrolls instead of running past the window's edge. A Row's `minHeight` stretches its children too.
- A SwiftUI app whose theme has no `theme dark` keeps its look when the system is in dark mode; its sliders and checkboxes turned dark.
- `padding` on a `Card` replaces the card's own 12 points in SwiftUI, Compose and Flutter apps, as on the web, and answers a click as the rest of the card does.
- A `Slider` with a `step` draws no row of marks in a Mac app.
- An app's name and identifier come from damn.json's `name` for the project's main file, so two apps no longer share one identifier. The identifier starts with `dev.damn` unless `ui.mobile.org` says otherwise.
- `<Image src>` in a SwiftUI app reads a full path, and `<Video sound="">` plays the video's own sound.
- A `spawn`ed task sees what `env.set` gave before it started, natively and in Dart, as on JavaScript.
- JavaScript: dividing two `toFloat()`s of untyped values (`size.width.toFloat() / size.height.toFloat()`) divided them as whole numbers: 1920 by 1080 gave 1. It gives 1.777... as natively.
- An error in markup says its line and column (a `{value}`, a loop, a handler, a tag that doesn't match); some said `0:0`.
- `onScroll` on a `ScrollView`: how far it's scrolled, in points, on every target, for a part of a page that changes as it scrolls.
- `screen.reducedMotion()`: whether the user asked the system for less motion.
- `color` on a `Slider` colours its track and on a `Checkbox` its box, the theme's `primary` without one, and `size` on a `Checkbox` sets its label's text.
- SwiftUI apps: a `Button`, a `TextField` and a `Checkbox` take the theme's `font`, and a Button's `padding`, `width`, `height`, `minWidth` and `minHeight` size the button itself, as on the web, instead of a box around it.
- `"ui": {"desktop": {"window": {"width": 1280, "height": 920, "minWidth": 1080, "minHeight": 720}}}` in damn.json: the size a Mac app's window first opens at, and the least it takes. Without it, a window opens at 960 by 640.
- SwiftUI apps: a `Slider` in a see-through view (`opacity` under 1) takes the mouse, and a `Button`'s `border` follows its rounded corners. A `Card` with a `height` answers a click all over.
- A damn.json needs no `version`: without one, all its settings were left out without a word. One that can't be read (no `name`, a comma too many) is said in a warning when building.
- A function whose last line gives something (`timer.after(...)`) can go where nothing is wanted back (`onDone: () -> Nil`), an `async func` too.
- On the web, a view after a `Sheet` in its `Stack`, or after it in a `Stack` around it (a dialog over the screen), is drawn over the sheet.
- `damn test` runs a file that uses `screen.capture`: under test it gives nil. It refused the file, though no spec called it.
- `game.image` draws a picture made in the program: `"data:image/png;base64,..."` as its name.
- `spec` can be the name of a parameter or a variable; it begins a test only before a quoted name.
- `damn add` ports date-fns, nanoid, papaparse, marked and semver so that they work: date-fns and marked give what the originals give, and the others pass their own tests. For any package: `Math.floor` and `Math.ceil` of NaN and Infinity (a crash on JavaScript and in Dart, 0 natively), `Math.random`, functions and classes set on a function (`marked.use = ...`), and an async test no longer stops the rest of its file.
- `damn add` checks that a port without tests of its own builds, says so when it doesn't, and doesn't send it for review.

## 0.7.3

- What an app kept with `storage` before the rename to Damn is found again: in a web page, a phone or a computer app, a key with nothing under the new name reads the old one. 0.7.1 and 0.7.2 didn't look there, so returning visitors seemed to have lost what they kept.
- `game.circle` with a radius of 0 or less draws nothing on every target; on a canvas it stopped the frame.
- A `<Game>` view in a browser without WebGPU no longer leaves an unseen second canvas on the page.
- Recording a camera whose recommended settings leave out the picture's size no longer ends the app.
- Security fix: on JavaScript, `record[key]` gave JavaScript's own `toString` or `constructor` for a key the record didn't have, and setting the key `"__proto__"` changed what its other keys gave (`w.admin` could become true from a name in a request). They're keys like any other now, as on the other targets.
- Cloudflare Workers: `schedule "..." func` becomes a cron trigger (in UTC; the build writes it in wrangler.toml, and refuses a schedule under a minute). `damn run --target worker` runs the schedules too.
- Cloudflare Workers: an async function called without `await`, and a `timer.after`, go on after the reply is sent (`ctx.waitUntil`); they were cut off. An error in one reaches `app.onError`.
- `durable class Room { ... }`: an object for each name that keeps its data (`this.sql`, `this.storage`), wakes itself (`this.alarm(ms)`) and holds WebSockets (`func socket`). `durable.get("Room", name)` calls it and `durable.connect("Room", name, req)` hands it a socket. In a Cloudflare Worker it's a Durable Object, whose binding and migrations the build writes; damn.json can name the class, so it can take over one that's already deployed, with its SQLite data. On every other target the objects live in memory, for `damn run` and specs.
- `storage.session.get(key)`, `.set(key, text)` and `.remove(key)`: texts for this visit only, in the browser's sessionStorage; on the other targets, while the program runs.
- `screen.hidden()`: whether the app is out of sight (a background tab, a minimized window, another app in front on a phone); the component draws again when it changes. `screen.onShow(f)` runs `f` each time it's shown again. Specs simulate it with `screen.simulateHidden(true)`.
- `"offline": true` in damn.json's `ui.browser`: a web app opens with no network after its first visit, at any screen's address. A `--release` build writes a service worker that keeps the page's files, one version at a time; online, a new version shows at the next load. `false` takes it away from browsers that have it.
- A `manifest.webmanifest` in the public folder is linked from the page.
- A class's method can be an `async func`.
- `db.batch([...])` in `sql`: several statements, all or none.
- `ratelimit.check("LOGIN", key)`: whether a key is still within a limit of damn.json's `"worker": {"ratelimits": ...}`. In a Cloudflare Worker it's Cloudflare's rate limiter, which the build puts in wrangler.toml; elsewhere the program counts by itself.
- `"worker": {"assets": "public"}` in damn.json: the files Cloudflare serves beside a Worker (`http.fetch("GET", "assets:/...")` and `server.pass` read them). The build's part of wrangler.toml is written again each time and the rest of the file is kept.
- `actual(web)` and `actual(worker)` give a page or a Cloudflare Worker a body of its own; without one, both use `actual(js)` (a page had none).
- A guide to putting a site or a service online (damnlang.org/deploy.html, and `damn guide deploy`): Cloudflare, GitHub Pages, Netlify, Node hosts, containers and your own Linux server.
- `server.pass(headers)`: a Cloudflare Worker (`--target worker`) that stands in front of a site lets the site answer, its reply sent on as it comes with these headers added. `http` in a Worker reads the files it was deployed with (`"assets:/about.html"`).
- The package `@damn/agent-pages`: Markdown for AI agents, for any site. A request with `Accept: text/markdown` gets the page as Markdown, and a missing page a 404 that says where to look. damnlang.org uses it.
- `<Video>`: plays a file or an address in web pages and SwiftUI apps (Mac and iPhone), with exact seeking, playback rate, and events for its time, its end and its errors. `parts` plays an edit (pieces of the file, each at its speed) without gaps or a new file, and `sound` another file's sound in its place, in SwiftUI apps.
- `microphone`: recording in a Mac app, to a 48 kHz WAV written as you speak, with a choice of device, a live level, and what went wrong if it stops.
- `camera` and `<CameraView>`: a live picture in a Mac app, and recording the camera with a microphone to one movie, in sync through pauses and long takes, with uncompressed sound.
- `damn agents --everywhere`: a small skill for the AI agents of the whole computer, so they know Damn before a project has it, also when speech recognition writes "dam". The help and `damn guide` begin with what the name means.
- `tracking`: a person's face, hands and upper body in each picture of a video file or live from the camera, and `tracking.cutOut` for a picture's subject on nothing, all on the Mac. `camera.open` takes `"track"`, and `"picture": false` to record without what the camera sees.
- Fixed: a `Video` with both a `width` and a `height` was squeezed to a square on iPhone and Mac.
- Fixed: with a recent Cargo, two native builds at once could fail with a missing file (the cache's cleanup didn't see that the other was running).
- Fixed: a Mac or iPhone app with an `&` in its name had a broken Info.plist.
- Fixed: `onAppear` never ran in SwiftUI and Jetpack Compose apps.
- `damn run --target web` serves parts of a file, so a video can be moved about in, and answers several requests at once.
- A game captured without a window (`DAMN_GAME_CAPTURE`) runs its timers and hears its WebSocket between frames, so an online game is drawn with the others in it.
- A `<Game>` view on a page is no longer blank while WebGPU gets ready: its 2D canvas stays until the first whole WebGPU frame is drawn, and a `--target webgpu` page shows its launch screen until then instead of black. Both fetch their assets all at once.
- `game.sound` gives a handle: `stop()` ends the sound and `volume(to, seconds)` fades it; `{"loop": true}` plays it again and again. It also plays samples made in code (`game.sound(samples, {"rate": 22050})`) or a WAV file's bytes. On every target. On a page, a loop started before the first press begins with it, and sounds in a `<Game>` view are no longer silent after one.
- Fixed: `websocket.connect` in a WebGPU game (`--target webgpu`) goes over the browser's own WebSocket, where it tried a TCP connection a page can't make.
- `game.ui` menus read `justify` and `align`, as screens do, so a `Column` as big as the game centres a dialog in it (`examples/game/dialog.dnx`), and a `Text` takes `align="center"`. Fixed: padding by side (`padding="10 20"`) was ignored in the JavaScript and Flutter builds.
- Fixed: a `game.ui` view with a `shadow` written as text (`"0 8 24 #1c191722"`) stopped a Flutter game, and other targets left the shadow out. It's drawn softly on every target now.
- Fixed: a component in a file imported `as hud` has one name: its own file says `game.ui("Score", ...)` whether that file or another starts the program, and the importer says `"hud.Score"`, or `<hud.Score />` in its markup. Such a component can also use its own file's components, functions, types and variables, which it couldn't under a name.
- Fixed: `game.padAxis` was always 0 in Android builds of Flutter games (issue 22), and a controller there only showed up at its first button. The build writes the `MainActivity.kt` that hands controllers to the plugin.
- `screen.simulateFold("half")`, for specs: `screen.fold()` gives that fold (or a record's `state`, `angle`, `panels` and `hinges`) instead of the device's, so a spec can test a layout for a foldable.
- `game.line3d(points, colour, width?, dash?)` draws a line through points in 3D, on every target: hidden by what is in front of it, as many pixels wide near as far, in its own colour whatever the light, and dashed in metres with `"0.3 0.2"`. See `examples/game3d/lines.dn`.
- Two enums may have a case of the same name (two files' `SlowDown`): each file's bare `SlowDown` is its own. It was the wrong enum's, or a web page that stayed blank. A bare case that could be two enums' is an error that says which to write, and a file imported under a name can write `Goal.SlowDown` for its own enum.
- A parameter or variable may be named `self` (`func twice(self: Int)`): it broke the native build and gave wrong results on the web.
- A background task (`spawn`) has the top-level values of the modules it uses (`plist.parse` in a task failed natively), and in a program without a `func main`, those its function reads.
- `js.get`, `js.set`, `js.keys`, `js.hasKey` and `js.merge` take an object of a class on every target (they failed natively and on Dart).
- `env.flags(["no-open"])` with `--no-open` gives `"no-open": true`, not `"open": false`.
- `tcp.startTls` waits up to 10 seconds for its handshake, whatever the last `tcp.receive` waited (after `receive(conn, 0)` it failed at once natively).
- `websocket.connectLater(url, headers, waitMs, onDone)` connects while the program goes on: a game keeps drawing, and `onDone` gets the socket once it's open or couldn't be. Under it, `tcp.open` and `tcp.opened`. Also, a class's `init` may `return` early on Dart.
- A function, class, enum case or top-level value of the program is the one its name means on every target, whatever built-in one has that name: on JavaScript `round`, `len`, `sum`, `min` and others lost to the built-in ones without a word, and a function named `fetch` or `setTimeout` was the one the runtime called. An enum may have cases `Ok`, `Err`, `Some` and `None`. Nothing at the top of a file can be named `self`, which check now says.
- Natively, functions of number lists run on plain numbers: a function whose parameters, locals and result are `Int`, `Float`, `Bool` or lists of them reads, sets, pushes and loops over the items where they are, with the same checks and messages. A dot product of 1000 items, 10000 times: 9 ms (79 ms before; 20 ms on Node).
- Natively, a list of numbers is kept packed: 8 bytes an item (1 for a `Bool`) instead of 24, with nothing to change in a program.
- `[1, 2.5]` is a `[Float]` on every target: it prints `[1.0, 2.5]` natively and on Dart too.
- A `for` over a list goes over the items there when it starts, on every target, even if its body adds to the list (it never ended on JavaScript, and stopped with an error on Dart).
- `image.drawText` writes on a picture with the computer's own fonts: a family, size, weight, colour, lines broken to a width, emoji and any script, for subtitles and captions. `image.measureText` gives its size and `image.roundedRect` puts a box behind it. Natively on a Mac, an iPhone and an iPad; elsewhere it writes with the small font of `image.text`.
- `image.png` is much quicker: a 1080 by 200 caption takes 8 ms natively (about 700 before this release), and `image.new` next to nothing. The files are 1 or 2% bigger, and still the same bytes on every target. To make many at once, `spawn` a function that makes some of them: natively each runs on a core of its own.
- Lists have `repeat`: `[0].repeat(1000)` is a list of a thousand zeros.
- Functions of numbers stay quick natively when they use `if` as a value (`let x = if a > b { a } else { b }`) or `math.abs`, `math.min` and `math.max` of whole numbers. So do functions that make lists of lists of numbers (`[[Float]]`, `[[Int]]`, `[[Bool]]`): one that keeps the rows it works out took 414 ms, and takes 50 now.
- Hashes and checksums are quick natively: `hash.sha256` of 16 MB takes 0.8 s and `compress.crc32` 0.05 s in a release build (tens of seconds before), since `bits` works in number code. `bits` is quicker on JavaScript too, for numbers up to 2^32. New: `hash.sha256File(path)`, for a file of any size.
- Fixed: a native game that couldn't draw (a computer with no GPU) or failed in a frame said so but never ended while a timer or a connection was open.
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
