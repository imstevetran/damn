# What Damn lacked for the online part

1. **The WebSocket client isn't on phones** (`core/docs/limitations.md` says so, and `pagesocket`
   and `wss://` aren't in Flutter apps). The game plays alone there until it is; an iPhone or
   Android browser plays online through the page the server serves.

       let s = websocket.connect("wss://island.example/play")   // on a phone: s.open is false

2. **Connecting blocks the game natively.** `websocket.connectWith(url, {}, waitMs)` holds the
   frame until the server answers or `waitMs` passes. Worked around with a one-second wait and
   retries further and further apart. Wanted: a connect that calls back, as the page's does.

3. **`js.set` can't set a class instance's field natively** (it can on JS), and `js.keys` can't
   list them, so reading a class from JSON takes a line for each field (`src/wire.dn`).

       class P { var x: Float = 0.0 }
       let p = P()
       js.set(p, "x", 2.0)   // JS: works. Native: "Cannot set properties of object (setting 'x')"

4. **A spec can't fold the screen.** There's `screen.simulateWindows` but no
   `screen.simulateFold(...)`, so the HUD's layout takes the fold as a parameter (`arrange` in
   `src/hud.dnx`).

5. **`server.listen` that can't open its port doesn't end a program with timers.** It prints
   "can't listen on port ...: Address already in use" and the program goes on with its timers,
   serving nobody.

       func main() {
           timer.every(50, () -> {})
           server.listen(18797, (req) -> nil)   // the port is taken: the program never ends
       }

6. **Stopping `damn run --target js server.dn` leaves its Node process running**, still holding the port.

7. **`damn run game.dnx` and `damn build game.dnx` make a Flutter app**, while the same game named
   `.dn` runs natively (with wgpu). A game with no components could run natively under either name.
