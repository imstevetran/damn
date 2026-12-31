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
