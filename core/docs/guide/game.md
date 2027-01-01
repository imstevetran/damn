---
title: 2D games
description: game.run and its frame, drawing, text, pictures, sounds, the mouse and keys, menus, snapshots
modules: game.run, game.clear, game.rect, game.circle, game.line, game.text, game.textWidth, game.font, game.image, game.sprite, game.filtering, game.blend, game.unload, game.sound, game.tone, game.width, game.height, game.time, game.mouseX, game.mouseY, game.mouseDown, game.mousePressed, game.keyDown, game.keyPressed, game.touches, game.cursor, game.minSize, game.ui, game.snapshot, game.push, game.pop, game.translate, game.rotate, game.scaleBy
---

# 2D games

`game.run(title, width, height, frame)` opens the game and calls
`frame(dt)` every frame, with `dt` the seconds since the last frame. It
runs natively (wgpu), as a WebGPU or canvas page, and on phones through
Flutter. No import is needed.

```elysium
theme {
    primary: "#ffbe0b"
}

var x = 40.0
var score = 0

func main() {
    game.run("Ball", 480, 320, (dt) -> {
        x = x + 120.0 * dt
        if x > game.width() {
            x = 0.0
            score = score + 1
        }
        if game.mousePressed() {
            game.tone(440.0, 0.1)
        }
        game.clear("#14161f")
        game.rect(0.0, 300.0, game.width(), 20.0, "primary")
        game.circle(x, 160.0, 24.0, "#3a86ff")
        game.text("SCORE " + score, 12.0, 12.0, 20.0, "white")
    })
}
```

- A size of `game.run(title, 0, 0, frame)` fills the window or the phone's screen. Draw from `game.width()` and `game.height()`. `game.minSize(w, h)` says the least room the game needs; a smaller screen draws it smaller.
- Colours can name the roles of a `theme` block (`"primary"`, `"surface/50"`).
- Keys and buttons are better read as named actions, which players can remap. See `damn guide input`.
- `game.sound("hit.wav")` plays a WAV of the assets. `let music = game.sound("theme.wav", {"loop": true, "volume": 0.6})` plays one again and again: `music.volume(0.0, 2.0)` fades it out over two seconds and `music.stop()` ends it. Samples made in code play too: `game.sound(samples, {"rate": 22050})`, a list of numbers from -1 to 1. Keep the handle in a top-level `var music: Any = nil`, and start music once, not every frame.
- `game.sprite(name, sx, sy, sw, sh, x, y, w, h, color, angle)` draws part of a picture (a frame of a sheet). `color` multiplies it (white parts take it), its opacity fades it (`"#ffffff80"` is half see-through), and `nil` leaves it as it is. `angle` turns it about its middle, in radians, clockwise. A negative `w` or `h` mirrors it.
- `game.filtering("smooth")` blends the pictures drawn after it when they're scaled, for painted art; `"pixel"`, the default, keeps pixel art crisp. `game.blend("add")` makes what's drawn after it add its light (fire, sparks); `"normal"` goes back. `game.unload(name)` lets a picture, sound or model go from memory.
- `game.ui` draws menus, laid out with flexbox, and shows the pointing hand over their buttons by itself. `game.cursor("grab")` sets the pointer.
- `ease.cubicOut(t)` and `ease.tween(from, to, seconds, "cubicOut")` with `.step(dt)` move numbers smoothly.
- `<Game width={600} height={400} onFrame={(dt) -> { ... }} />` puts a game in a box of a page.
- For 3D, see `damn guide 3d`.
