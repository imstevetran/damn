# Gaps found making the score and the sound

Damn 0.7.0 at `e519f60`.

## 1. A sound can't loop, stop, or change its volume while it plays

`game.sound(name, volume)` plays a file once, at one volume. Music that follows the danger needs layers that loop on the beat and fade.

```elysium
game.sound("drums.wav", 0.5)   // no way to loop it, fade it out, or stop it
```

Wanted: `let s = game.sound("drums.wav", {"loop": true, "volume": 0.0})`, then `s.volume(0.5, 1.0)` (over a second) and `s.stop()`.

Workaround: the score is cut into bars and half bars that end in their own echo, and `src/audio.dn` starts the next ones on the beat at the volume they need. A layer enters within half a bar and can't stop before its file ends. The beat is only as exact as the frames.

## 2. A game can't play samples made in code

`game.sound` only takes the name of a file in the assets, and `game.tone` only makes a square wave. A synthesizer in Damn can't be heard without writing files first.

Wanted: `game.sound(samples, rate, volume)` with a `[Float]`, or a name given to samples (`game.makeSound("hit", samples, 22050)`).

Workaround: `src/render.dn` writes the WAVs into `src/assets` ahead of time (about 4 MB in the project and in each build).

## 3. `game.preload` doesn't fetch sounds on the web

It fetches models and pictures. On a canvas page a sound is fetched the first time it plays, so it's late then.

Workaround: the first frames play each file once at volume 0, one a frame.

## 4. `wait` as a field's name gives an error at 1:1

```elysium
class Music {
    var wait: Int = 0
}
```

says `1:1: expected expression`, pointing at the first line of the file and not at the name. It should name the word and its line (or allow it).

Workaround: another name.

## 5. `damn new game` puts `assets` where no build looks

The project gets `assets/` beside `src/`, but the entry is `src/game.dnx` and builds copy the `assets` folder beside the program (`src/assets`). The web build ends without the sounds and says nothing.

Workaround: the sounds are in `src/assets`.

## 6. A game whose entry is `.dnx` can't run natively

`damn run src/game.dnx` makes a Flutter app on a Mac, and so does `damn run --target native src/game.dnx`: any `.dnx` entry counts as a UI app unless that file itself uses `game.ui`, even when it only calls `game.run` (and `damn new game` makes the entry a `.dnx`). `DAMN_GAME_CAPTURE` is ignored then, though the project's `AGENTS.md` says the command opens a window.

Wanted: a program whose `main` calls `game.run` and that has no components is a game, whatever its extension.

Workaround: a `.dn` file that starts it (an import can't reach `main`):

```elysium
import "./game.dnx" as glow
import "./world.dn" as world

func main() {
    world.setup(glow.w)
    game.run("Glowfall", 0, 0, (dt) -> { glow.frame(dt) })
}
```
