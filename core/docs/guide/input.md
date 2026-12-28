---
title: Controls
description: named actions and axes, keys, mice, game controllers, combinations, sequences, rebinding, simulated input in specs
modules: input.bind, input.axis, input.down, input.pressed, input.value, input.rebind, input.nextPress, input.bindings, input.load, input.devices, input.keyboard, input.mouse, input.pad, input.simulate, input.tick
---

# Controls

Name actions instead of reading keys, so players can remap them.
- A binding can be:
  - a key or a button: `"Space"`, `"pad:A"`, `"mouse:right"`;
  - a combination: `"Ctrl+S"`, `"pad:LB+A"`;
  - a sequence: `"Down, Right, pad:A"`, with each step within half a second of the last.
- Ask `input.pressed` every frame.

```elysium
func main() {
    input.bind("jump", ["Space", "pad:A"])
    input.bind("save", ["Ctrl+S"])
    input.axis("moveX", ["Left", "A"], ["Right", "D", "pad:LX"])
    var x = 240.0
    game.run("Controls", 480, 320, (dt) -> {
        x = x + 200.0 * input.value("moveX") * dt
        if input.pressed("save") {
            storage.set("keys", json.stringify(input.bindings()))
        }
        game.clear("#14161f")
        game.circle(x, 160.0, 20.0, if input.down("jump") { "#ffbe0b" } else { "#3a86ff" })
    })
}
```

- A settings menu rebinds with `input.rebind("jump", [input.nextPress() ?? "Space"])`. `nextPress` gives the combination just pressed, such as `"Shift+J"`. `input.load(saved)` brings saved bindings back.
- Keyboards, mice and controllers are each an `InputDevice` (`input.devices()`), with `down`, `pressed`, `value` and `connected`.
- Specs try controls without the devices: `input.simulate("pad:A", 1.0)`, then `input.tick(0.016)` for the next frame.
