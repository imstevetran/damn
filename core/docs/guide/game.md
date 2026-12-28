---
title: 2D games
description: game.run and its frame, drawing, text, pictures, sounds, the mouse and keys, menus, snapshots
modules: game.run, game.clear, game.rect, game.circle, game.line, game.text, game.textWidth, game.font, game.image, game.sprite, game.sound, game.tone, game.width, game.height, game.time, game.mouseX, game.mouseY, game.mouseDown, game.mousePressed, game.keyDown, game.keyPressed, game.touches, game.cursor, game.minSize, game.ui, game.snapshot, game.push, game.pop, game.translate, game.rotate, game.scaleBy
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
- Keys and buttons are better read as named actions, which players can remap. See `elysium guide input`.
- `game.ui` draws menus, laid out with flexbox, and shows the pointing hand over their buttons by itself. `game.cursor("grab")` sets the pointer.
- `ease.cubicOut(t)` and `ease.tween(from, to, seconds, "cubicOut")` with `.step(dt)` move numbers smoothly.
- `<Game width={600} height={400} onFrame={(dt) -> { ... }} />` puts a game in a box of a page.
- For 3D, see `elysium guide 3d`.
