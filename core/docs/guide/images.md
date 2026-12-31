---
title: Pictures
description: the image module: read PNG and JPEG, fit, crop, rotate, blur, write text, save PNG and JPEG
modules: image, screen.capture, screen.captureDisplay
---

# Pictures

The `image` module is written in Damn and needs no import. It gives the
same pixels on every target.

- `image.decode(bytes)` reads a PNG or a JPEG, and turns a photo upright.
- `image.fit`, `image.crop`, `image.rotate`, `image.blur` and `image.text` change a picture.
- `image.drawText(img, words, x, y, {"font": "Avenir Next", "size": 44, "weight": 700, "color": "white", "width": 1100, "align": "center"})` writes with the computer's own fonts, smooth, with emoji and any script. Everything in the style may be left out: the font is the system's then. `width` breaks the lines to fit. Natively on a Mac, an iPhone and an iPad; elsewhere it's the small pixel font `image.text` writes with.
- `image.measureText(words, style)` gives `{width, height}` of the same text, and `image.roundedRect(img, x, y, w, h, radius, "#000000b0")` puts a box behind it. A new image is see-through, and its PNG stays so.
- Many pictures (a video's captions): `spawn` a top-level function that makes and saves some of them, once for each core (`damn guide async`).
- `image.png(img)` and `image.jpeg(img, quality)` give the bytes to save or send.

```elysium
func main() {
    let img = image.new(64, 64)
    for y in 0..64 {
        for x in 0..64 {
            if (x + y) % 8 < 4 {
                image.set(img, x, y, "#8a5a2b")
            }
        }
    }
    let small = image.fit(img, 32, 32)
    print(small.width + "x" + small.height)
    let png = image.png(small)
    fs.writeBytes("tile.png", png)
    let back = image.decode(fs.readBytes("tile.png") ?? [])
    print(back != nil)
}
```

- Pictures from `files.pick` arrive as bytes: `image.decode(file.bytes)`.
- A game view's picture comes from `game.snapshot((png) -> ...)`.
- `screen.capture((png) -> ...)` gives the app's own screen as PNG bytes (`[Int]?`, nil if it couldn't), in pages and Flutter apps, without the dev tools. Send it with `share.file("screen.png", png ?? [])`, or decode it with `image.decode`.
  - On the web it's drawn from the page's elements: a web font the page can't reach draws in a fallback.
- `screen.captureDisplay((png) -> ...)` asks the user for a screen, window or tab (the browser's getDisplayMedia, from a click), and gives one frame as a PNG, or nil if they cancel. Pages only.
- Elsewhere (Node, natively, a Dart program, a board) the build refuses them with a message.
- Decoding a large photo takes a few seconds. Fit it to the size you need before changing it.

## Video

`<Video>` plays a file or an address, streamed as it plays. It works in a
web page and in SwiftUI apps (`--target swiftui-macos` for a Mac,
`--target swiftui` for an iPhone); the other targets refuse it when they're
built.

```damn
component Player {
    state playing = false
    state now = 0.0

    render {
        <Column>
            <Video src="assets/talk.mp4" playing={playing} time={now} width={480}
                onTime={t -> { now = t }}
                onPlaying={on -> { playing = on }}
                onEnd={playing = false} />
            <Button label="Play" onClick={playing = true} />
            <Button label="To the question" onClick={now = 72.5} />
        </Column>
    }
}
```

- `src` is a file in `assets`, an address, or in an app a file's full path (`/Users/ann/talk.mp4`). A new `src` takes the old one's place, at the same `time`.
- `time` is in seconds. Keep it in `state` with `onTime`, which comes about ten times for each second of video: a time it didn't just give is a place to go to, exactly. Keep what `onTime` gives as it is (round it where you show it), or the video goes to the rounded time.
- `onPlaying` says when it starts or stops by itself: its own `controls`, a headset, or a browser that wants a click before it plays sound.
- `rate` (0.25 to 4) keeps the voices' pitch, `volume` is 0 to 1, and `muted`, `controls` and `fit` (`"contain"`, `"cover"`, `"fill"`) are as they sound. Without a `width` or a `height` it keeps the video's shape.
- `parts={[{"from": 2.0, "to": 4.0}, {"from": 8.0, "to": 9.0, "rate": 2.0}]}` plays pieces of the file one after another with no gap, without making a new file: an edit, in seconds of the file. `time`, `onTime` and `duration` are then in the edit's own time. Change the list and it plays the new edit from `time`. SwiftUI apps only.
- `sound="/Users/ann/clean.wav"` plays another file's sound in place of its own, beside the whole file, so `parts` cuts both. SwiftUI apps only.
- `onReady` gives `{duration, width, height}`, and `onError` says why it can't play.

See `examples/video/player.dnx`: a transcript that follows the video.
