---
title: HTTP requests
description: http.get, http.fetch, bytes, downloads that resume, uploads that survive a dropped connection, forms with files
modules: http, multipart.body, multipart.field, multipart.file, upload.send, upload.sendBytes
---

# HTTP requests

- `http.get(url)` gives the reply's text, or `nil` when the request fails.
- `http.fetch(method, url, body, headers)` gives the whole reply as `{status, headers, body, bytes}`.
  - A 404 is a reply too; `nil` means there was no reply at all.
  - `bytes` is the body as it came (a picture, a file).
- A body that is a list of numbers is sent as those bytes. Any other body is sent as text, and a record is sent as JSON.
- Inside an `async func`, an `http` call lets other work go on while it waits.

```elysium
async func main() {
    let text = http.get("https://example.com/") ?? ""
    print(text.length > 0)
    let reply = http.fetch("POST", "https://example.com/api/notes", {"title": "Lunch"}, {"authorization": "Bearer token"})
    if reply != nil {
        print(reply.status)
    }
    let saved = http.download("https://example.com/big.zip", "big.zip", {"retries": 3})
    print(saved != nil)
}
```

- `http.download(url, path, {"retries": 3})` saves a file as it comes in:
  - a dropped connection or a 5xx is tried again, carrying on from the bytes already saved;
  - a later run carries on too, while the server's file is the same one.
- `multipart.body([multipart.field("note", "Lunch"), multipart.file("photo", "a.png", "image/png", bytes)])` makes a form with files. Send it as `http.fetch("POST", url, form.bytes, form.headers)`.
- `await upload.send(url, path, {})` sends a big file in parts and carries on after a dropped connection (the tus protocol). On the server, `upload.receive(req, folder, {})` takes it.
