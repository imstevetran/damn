---
description: where a person's face, hands and body are, in a video file or live from the camera, and cutting a person out of a picture, in a Mac app
modules: tracking
---

The `tracking` module works in a Mac app (`--target swiftui-macos`), on the
Mac itself: nothing is downloaded or sent. The other targets refuse it when
they're built.

```damn
var mouths: [Any] = []

func heard(e: Any) {
    if e.kind == "frames" {
        for r in e.frames {
            if r.face != nil { mouths.push({"time": r.time, "lips": r.face.innerLips}) }
        }
    } else if e.kind == "done" {
        print(e.count + " pictures")
    } else {
        print(e.why)
    }
}

component Follow {
    render {
        <Button label="Follow" onClick={tracking.follow("/Users/ann/take.mov", {}, heard)} />
    }
}
```

- There's one record for each picture of the file, in order: `{time, face, hands, body}`. `time` is the picture's own time in seconds: use it, not a count of pictures.
- Places are `{x, y}` from 0 to 1 across and down the picture. Left and right are the person's own, so their left hand is on the picture's right.
- `face` is nil or `{x, y, width, height, turn, tilt, nod, confidence, pointsConfidence}` (angles in degrees), with lists of places `outerLips`, `innerLips`, `leftEye`, `rightEye`, `leftBrow`, `rightBrow`, `nose`, `outline`, and `leftPupil` and `rightPupil`.
- `hands` has up to two: `side` (`"left"`, `"right"` or nil), `wrist`, and for each finger `thumb`, `index`, `middle`, `ring` and `little` its joints `index1` to `index3` and `indexTip`. `body` is nil or has `nose`, `neck`, and left and right `Eye`, `Ear`, `Shoulder`, `Elbow`, `Wrist` and `Hip`. Each place has its own `confidence`, and is nil when it isn't seen.
- `{"hands": false}` (or `face`, `body`) leaves out what isn't needed, which is quicker. `{"save": "/Users/ann/take.jsonl"}` writes the records to a file, one to a line, instead of giving them to the app.
- The first time, the Mac reads its models, which can take some seconds.

Live, from the camera (see `damn guide camera`):
`camera.open({"track": true}, heard)` gives a "track" event for each picture
there's time for: the newest one, so the recording never waits. A recording
saves them beside it, `take.jsonl` beside `take.mov`, in the recording's own
time, pauses left out. With `"picture": false` the movie has only the sound:
what the camera sees is written nowhere. For every picture's record, record
the picture and `follow` the file after.

`tracking.cutOut(from, to, (e) -> print(e.why ?? "saved"))` saves a picture's
person or thing as a PNG with nothing around it.

See `examples/tracking/follow.dnx`.
