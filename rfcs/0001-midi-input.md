# RFC: MIDI keyboards and controllers as input

- Start date: 2026-12-27
- Issue: #24
- Status: accepted (decided by the maintainers while building it; change it with a new RFC). Built: the names, reading the bytes (in `input`, the same on every target), the web's Web MIDI and `input.midiReceive`. Still to build: midir natively, then WebGPU and phones.

## What it adds or changes

`input` reads MIDI devices as it reads keyboards and game controllers. A
key, a knob, a fader and the pitch wheel each get a control name, so they
bind to actions and axes like any other control:

```elysium
func main() {
    input.bind("kick", ["midi:C2", "Space"])
    input.axis("filter", [], ["midi:cc74"])
    game.run("Pads", 480, 320, (dt) -> {
        if input.pressed("kick") {
            print("kick at " + input.value("midi:C2"))   // the velocity, 0 to 1
        }
        game.clear("#14161f")
        game.circle(240.0, 160.0, 20.0 + 100.0 * input.value("filter"), "#3a86ff")
    })
}
```

## The names

| Control | Name | `value` | `down` |
| --- | --- | --- | --- |
| A key (note) | `midi:C4`, `midi:F#3`, `midi:Bb5`, or by number `midi:note60` | its velocity, 0 to 1, while held; 0 when let go | while held |
| A knob or fader (control change) | `midi:cc7` (0 to 127) | 0 to 1 | above 0.5 |
| The pitch wheel | `midi:pitch` | -1 to 1, 0 at rest | never |
| Channel pressure (aftertouch) | `midi:pressure` | 0 to 1 | above 0.5 |
| The sustain pedal | `midi:cc64` (a control change like any other) | 0 or 1 | while pressed |

- **Octaves:** C4 is note 60, middle C, as in scientific pitch notation and
  most DAWs (Ableton, Logic, FL Studio's default). A device that calls it C3
  (Yamaha's convention) is one octave off; `midi:note60` names it exactly.
- **Sharps and flats** both work (`midi:C#4` and `midi:Db4` are the same key).
- **Channels:** a name with no channel hears every channel, which is what a
  keyboard player expects. `midi:ch10:C2` hears only channel 10 (drums by
  General MIDI convention).
- **Several devices:** `midi:` is any device, `midi2:` the second one
  connected, as `pad2:` is for controllers.
- **Sequences and combinations** work as for other controls: a chord is a
  combination (`"midi:C4+midi:E4+midi:G4"`), a riff a sequence.
- `input.nextPress()` gives `midi:...` names, so a settings menu can learn a
  key ("press the key for kick").
- `input.devices()` lists each MIDI input as an `InputDevice` of kind `"midi"`.

## Why

Music games, visualizers and live tools want a keyboard or a pad controller,
and the device's knobs as sliders. Without it they'd need a platform library
in another language, which is what Elysium is for avoiding.

## How it works on each target

- **Native (macOS, Linux, Windows):** the `midir` crate (MIT): CoreMIDI,
  ALSA and WinMM. Messages arrive on midir's thread and are queued; each
  frame reads the queue, as `pads.rs` does for controllers.
- **Web:** the Web MIDI API (`navigator.requestMIDIAccess`), next to the
  Gamepad reading. Chrome, Edge and Firefox have it; Safari doesn't, and
  there the devices list is empty. The browser asks the user's permission
  the first time a program binds a `midi:` control.
- **Flutter, SwiftUI, Compose, ESP32:** not yet. The devices list is empty
  and `midi:` controls read 0, so the program still runs (with its other
  bindings). A later step can use CoreMIDI on iOS, `android.media.midi` and
  an ESP32's USB host or UART MIDI.
- **Specs:** `input.simulate("midi:C4", 0.8)` presses a key with that
  velocity, as for any control.

## What it costs

No new syntax. One crate natively (midir and its platform bindings, about
200 KB in a program that uses MIDI; nothing otherwise, as it's only linked
when the program names a `midi:` control).

## Other ways

- **Notes as numbers only** (`midi:60`): exact but unreadable, and clashes
  with control-change numbers. Both are kept: names for people, `note60` for
  exactness.
- **A separate `midi` module** with callbacks: more power (sysex, clock), but
  then MIDI wouldn't bind to actions and remap like every other control. A
  module for output, clock and sysex can come later beside this.

## Open questions

- MIDI output (lights on a pad controller, sending notes): a later RFC.
- MIDI 2.0's higher resolution: values are already 0 to 1, so they can carry
  it when the platforms deliver it.
