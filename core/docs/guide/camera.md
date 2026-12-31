---
description: the camera in a Mac app: a live picture, choosing a camera, recording it with a microphone to one movie in sync
modules: camera
---

The `camera` module records in a Mac app (`--target swiftui-macos`). The
other targets refuse it when they're built. For sound alone, see
`damn guide microphone`.

damn.json says why the app looks and listens, in the words macOS shows when
it asks:

```json
{ "name": "studio", "permissions": { "camera": "To record you.", "microphone": "To record your voice." } }
```

```damn
var cam: Any = nil

component Studio {
    state id = -1
    state said = ""

    func heard(e: Any) {
        if e.kind == "level" {
            said = math.floor(e.seconds) + " seconds"
        } else if e.kind == "saved" {
            said = "Saved " + e.path
        } else if e.kind == "failed" {
            said = "" + e.why
        }
    }

    func start() {
        cam = camera.open({"size": "1920x1080", "fps": 30}, heard)
        id = cam.id
    }

    render {
        <Column onAppear={start()}>
            <CameraView camera={id} width={640} height={360} fit="cover" />
            <Button label="Record" onClick={cam.record("/Users/ann/take.mov")} />
            <Button label="Pause" onClick={cam.pause()} />
            <Button label="Go on" onClick={cam.resume()} />
            <Button label="Save" onClick={cam.stop()} />
            <Text>{said}</Text>
        </Column>
    }
}
```

- `open` takes `device` (a camera's id), `microphone` (a microphone's id, or `false` for none), `size` and `fps`, each of which may be left out. It's then the system's own choice of each, the camera's largest widescreen picture, and its fastest rate up to 60.
- `CameraView` is mirrored, as people expect to see themselves; `mirrored={false}` shows it as it is. The file is never mirrored.
- The file is a `.mov`: HEVC pictures and uncompressed 48 kHz, 24-bit sound, with no automatic gain, echo cancelling or noise suppression. It's written as it comes, and after a crash it plays up to its last second or so. `Video` and FFmpeg open it.
- A pause leaves no gap: picture and sound are cut at the same moment and stay together through a long take.
- `record` takes a full path, and never writes over a file: "failed" says there's one already.
- "ready" says what was opened (`width`, `height`, `fps`, `camera`, `microphone`). Record after it.
- "level" comes about 20 times a second, recording or not: `level`, `clipped`, `seconds`, `recording`, and `dropped`, the frames the recording has lost.
- "failed" has `why` and the `path` of what was recorded until then, or nil. After an unplugged device, a full disk or a refusal the camera is closed: `open` again.
- `"track": true` finds the person's face, hands and body live, and saves them beside the recording; `"picture": false` records the sound and the tracking without what the camera sees (`damn guide tracking`).
- `camera.ask`, `camera.devices` (each with its `sizes`, best first) and `cam.close()` are as the microphone's.
- `ELYSIUM_CAMERA=test` in the app's environment gives a picture that flashes with a beep each second, with no permission asked (`CameraView` stays black).

See `examples/camera/studio.dnx`: record, pause, save and play it back.
