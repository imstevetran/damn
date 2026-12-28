---
title: Pictures
description: the image module: read PNG and JPEG, fit, crop, rotate, blur, write text, save PNG and JPEG
modules: image
---

# Pictures

The `image` module is written in Elysium and needs no import. It gives the
same pixels on every target.

- `image.decode(bytes)` reads a PNG or a JPEG, and turns a photo upright.
- `image.fit`, `image.crop`, `image.rotate`, `image.blur` and `image.text` change a picture.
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
- Decoding a large photo takes a few seconds. Fit it to the size you need before changing it.
