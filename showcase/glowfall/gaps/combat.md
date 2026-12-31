# Gaps found while writing the creatures, combat and drops

## 1. No way from a place in 3D to its place on the screen

`game.camera` sets the view, but nothing says where a 3D place is drawn, so 2D text (a damage number, a name) can't follow a creature. Wished for:

```elysium
let at = game.project(c.x, 2.0, c.z)   // {x, y, visible}
game.text("40", at.x, at.y, 20.0, "white")
```

Workaround: the numbers are seven-bar digits made of `game.mesh` in the world (`drawNumber` in `src/combat_look.dn`).

## 2. A local named like a built-in module hides the module in other functions

```elysium
func a(x: Float) -> Float {
    let ease = if x > 5.0 { 1.0 } else { 0.5 }
    x * ease
}
func b(t: Float) -> Float {
    let s = 1.0 + ease.cubicOut(t)   // `ease` isn't defined. If it's a library, add it with `damn add ease`
    s
}
```

Workaround: another name for the local.

## 3. Giving a nil variable a value doesn't make it non-nil

```elysium
var l = find(3)          // Look?
if l == nil {
    l = Look(3)
}
print(l.id)              // `l` may be nil
```

Workaround: `let l = find(3) ?? Look(3)`.

## 4. An `if` can't be the right side of a comparison

```elysium
if n >= if big { 2 } else { 9 } {   // expected expression
```

Workaround: a `let` before it.

## 5. `damn run game.dnx` opens a Flutter app, even with `--target native`

The brief's `DAMN_GAME_CAPTURE=shot.bmp DAMN_GAME_FRAMES=90 damn run src/game.dnx` never writes the picture: a `.dnx` file goes to `flutter run -d macos`, though `damn run --help` calls the default target native, and the file holds no component, only `game.run`.

Workaround: copy the file to one ending in `.dn` (`cp src/game.dnx src/cap.dn`), run that, and delete it.
