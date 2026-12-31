# Gaps found while making the boss

## `damn run --target native` on a `.dnx` game runs Flutter

`damn run src/game.dnx` builds a Flutter app, though the file only calls `game.run` and has no
markup. `--target native` doesn't change that: it is ignored without a word, and
`DAMN_GAME_CAPTURE` then waits on Flutter.

```sh
DAMN_GAME_CAPTURE=shot.bmp DAMN_GAME_FRAMES=90 damn run --target native src/game.dnx   # Flutter
cp src/game.dnx src/zz_game.dn
DAMN_GAME_CAPTURE=shot.bmp DAMN_GAME_FRAMES=90 damn run --target native src/zz_game.dn # native, at once
```

Expected: `--target native` builds natively whatever the file's ending (or says it can't), and a
`.dnx` whose `main` calls `game.run` is a game by default, as the same code in a `.dn` is.

Workaround: the copy above, deleted afterwards; or a `.dn` that shows one part, such as `src/boss_stage.dn`.
