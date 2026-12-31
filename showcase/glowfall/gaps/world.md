# Gaps found by the island and day and night (world)

## A function named `some` isn't called in its own file

```damn
func some(n: Int) -> Float {
    n * 0.5
}

func main() {
    print(some(3))
}
```

Expected `1.5`; it prints `3` (`3.0` through a Float), on js: the call compiles
to its argument, as if it were the optional's `some`. `damn check` says
nothing. From another file, `island.some(3)` calls the function, so the same
code gave a full island when imported and an empty one when run on its own.
Either the user's function should win, or defining `some` should be an error.

Workaround: name it something else (`chance` in `src/island.dn`).

## `damn run` on a `.dnx` game starts Flutter until something calls `game.ui`

`damn run src/game.dnx`, and `damn run --target native src/game.dnx` too, runs
`flutter run -d macos` when no file calls `game.ui`, though the program calls
`game.run` and `--help` says the default target is native. A game whose HUD is
drawn with `game.text` is a game as well; where Flutter hangs, so does
`DAMN_GAME_CAPTURE`.

Expected: a program that calls `game.run` runs natively, `.dnx` or not.

Workaround: the same `main` in a `.dn` file (it may import `.dnx` ones).

## On the web, a `let` in `main` is worked out before what's above it

```damn
let xs: [Int] = []

func main() {
    xs.push(7)
    let first = xs[0]
    game.run("G", 0, 0, (dt) -> {
        game.text(first, 20.0, 20.0, 20.0, "red")
    })
}
```

`damn build --target web` makes `first` a variable of the whole page and sets
it before it calls `main`, so the page stops with "position 0 is outside the
list (it has 0 items)". Natively it runs.

Workaround: do that work in a function `main` calls.
