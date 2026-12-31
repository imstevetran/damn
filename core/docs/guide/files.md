---
title: Files
description: files.pick, the camera, drop and paste, fs bytes, share.file, share.text, share.link and the clipboard
modules: files, fs, share, clipboard, string.toBytes, string.fromBytes
---

# Files

- `files.pick(options, done)` asks the user for files: the browser's chooser, the system's file dialog, or a phone's Photos or Files. With `"camera": "back"` it opens the camera instead.
  - `done` gets each file as `{name, type, size, bytes, path}`. `path` is where it is on a computer (nil in a page and on a phone).
  - `"read": false` leaves the bytes out (`[]`). Use it for videos and other big files: play the path with `<Video src={path}>`, read a part with `fs.readRange`, or hand it to `process.run`.
  - In a web page, any view takes `onDrop` and `onPaste`, which give files the same way; in a Mac app (`swiftui-macos`), `onDrop`. `readFiles={false}` on the view leaves the bytes out.
- `files.reveal(path)` shows a file in Finder, Explorer or the file manager.
- Bytes are `[Int]`, each from 0 to 255. `fs.readBytes(path)` gives a `[Int]?` and `fs.writeBytes(path, bytes)` writes them. `fs.readFile` and `fs.writeFile` do the same for text.
- Files the program carries go in an `assets` folder beside its source. `env.resource("tool.py")` gives the full path of one (`String?`), also in a Mac app, for `process.run` or `<Video>`; `fs.readFile("assets/a.txt")` reads one.
- `share.file(name, bytes)` gives the user a file:
  - a download on a page;
  - the share sheet on a phone;
  - the Downloads folder on a computer, where it returns the path.
- `share.text(text)` and `share.link(url, title)` hand text or a link to another app: the share sheet on a phone and in a browser that has one (`navigator.share`, from a click), else the clipboard (a link: its address). Both give whether it went.
- `clipboard.copy(text)` and `clipboard.copyPicture(png)` copy. A browser copies only from a click.

```elysium
component App {
    state said = "Choose a photo"

    render {
        <Column padding={16} spacing={8} onDrop={(got) -> { said = got.length + " dropped" }}>
            <Button label="Choose" onClick={
                files.pick({"accept": ["image/*", ".pdf"], "multiple": true}, (got) -> {
                    said = got.map((f) -> f.name + " (" + f.size + " bytes)").join(", ")
                })
            } />
            <Button label="Take a photo" onClick={
                files.pick({"camera": "back"}, (got) -> { said = "took " + got.length })
            } />
            <Button label="Save a note" onClick={
                said = share.file("note.txt", string.toBytes("Hello")) ?? "shared"
            } />
            <Text>{said}</Text>
        </Column>
    }
}
```

To send bytes over HTTP, see `damn guide http`. To read and change pictures, see `damn guide images`.
