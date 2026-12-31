---
description: the microphone in a Mac app: permission, choosing a device, a live level, recording to a WAV file
modules: microphone
---

The `microphone` module records in a Mac app (`--target swiftui-macos`). The
other targets refuse it when they're built.

damn.json says why the app listens, in the words macOS shows when it asks:

```json
{ "name": "recorder", "permissions": { "microphone": "To record your voice." } }
```

```damn
var mic: Any = nil

component Recorder {
    state level = 0.0
    state said = ""

    func heard(e: Any) {
        if e.kind == "level" {
            level = e.level
        } else if e.kind == "saved" {
            said = "Saved " + e.seconds + " seconds"
        } else if e.kind == "failed" {
            said = "" + e.why
        }
    }

    render {
        <Column onAppear={mic = microphone.open({}, heard)}>
            <Text>{"Level " + math.round(level * 100.0) + " " + said}</Text>
            <Button label="Record" onClick={mic.record("/Users/ann/take.wav")} />
            <Button label="Pause" onClick={mic.pause()} />
            <Button label="Go on" onClick={mic.resume()} />
            <Button label="Save" onClick={mic.stop()} />
        </Column>
    }
}
```

- The file is WAV, 48 kHz and 24 bits, as the microphone gives it: no automatic gain, echo cancelling or noise suppression. It's written as you speak, so a long take needs no memory, and after a crash the file plays up to its last second or so.
- `record` takes a full path, and never writes over a file: "failed" says there's one already.
- "level" comes about 20 times a second, recording or not: `level` (the loudest since the last one, 0 to 1), `clipped` (too loud: it's cut off), `seconds` recorded without the pauses, and `recording`.
- "failed" has `why`, and the `path` of what was recorded until then, or nil. After an unplugged device or a refusal the microphone is closed: `open` again.
- `microphone.ask((answer) -> ...)` gives "allowed" or "refused" before you open it; `open` asks by itself too. The system asks only once: after a refusal the user changes it in System Settings.
- `microphone.devices((list) -> ...)` gives `{id, name, isDefault}` for each; open one with `{"device": id}`.
- `mic.close()` lets go of it, and finishes a recording first, as quitting the app does.
- `ELYSIUM_MICROPHONE=tone` in the app's environment plays a test tone in its place, with no permission asked.

See `examples/microphone/recorder.dnx`: devices, a level meter, record, pause and save.
