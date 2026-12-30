# Known limitations

What Damn can't do yet, so nobody finds out the hard way (and says the name for the wrong reason). Each item is
on the [roadmap](https://github.com/imstevetran/damn/blob/main/ROADMAP.md)
or open for a contribution. If something here is wrong, or missing, say so
on [Discord](https://discord.gg/b2jmJ65ep5) or in an issue.

## The project

- **One maintainer, before 1.0.** A minor release (0.5.0) may still change
  the language; the [changelog](https://github.com/imstevetran/damn/blob/main/CHANGELOG.md)
  says what to write instead. Plan for that if you ship with it today.
- **Whole numbers on the web stop at 2^53.** An `Int` is exact up to 2^63
  natively and on Dart, but up to 2^53 (9,007,199,254,740,991) on the web
  and Node, where it is a JavaScript number. Past that the program stops
  (`whole number too big: ...`) instead of giving a wrong answer, so it
  stops sooner there.
- **A young registry.** Many npm packages port with `damn add` on the
  spot, but not all: see [Porting JavaScript](PORT.md) for what the porter
  doesn't handle yet (for example a class's static members passed down to
  a subclass).

## Servers

- The `server` module runs on one thread: `async func` handlers take turns
  while they wait, but work that keeps the processor busy holds up the
  others. There's no HTTP/2.
- Passkeys (`passkey`) are checked natively and on Node, not on the Dart
  target, and their attestation (which maker's authenticator made one) isn't
  checked: a site takes any authenticator, as most do.
- The WebSocket client (`websocket`) isn't on phones yet, `wss://` isn't in
  Flutter apps, and in a web page it can't wait for a message (`listen`
  gets them).

## Games

- 3D is simple: shapes, glTF and OBJ models, a few lights, shadows on the
  ground and animated glTF models. No scene editor, physics or particles.
- A text field in a game's menus (`game.ui`) has a caret, a selection, and
  copy, cut and paste by the keys, but no right-click menu, no double-click
  to pick a word, and no caret drag handles on a phone. An app's own screens
  (`.dnx`) have full text fields everywhere.

## Boards

- `--target arduino` and a Raspberry Pi have pins, I2C, SPI, Wi-Fi,
  `http`, MQTT (with TLS) and `json`, but drivers only for a few parts
  (BME280, SHT31, BH1750, MCP3008, the SSD1306 display). For other parts a
  program sends the bytes itself.
- Boards with 2 KB of memory (the Arduino Uno R3) aren't supported.

## Tools

- Debug builds have dev tools (the step bar; on the web, the inspector),
  but there's no step-by-step debugger yet.
- A UI app is built on the desktop it's for (Flutter's rule): a macOS app
  on a Mac, a Windows app on Windows. Games and command-line programs
  cross-build for Windows from any computer.
