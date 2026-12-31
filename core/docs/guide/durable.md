---
title: Durable classes
description: objects that keep their data and hold WebSockets, Durable Objects on Cloudflare
modules: durable.Socket, durable.Storage
---

# Durable classes

A `durable class` is an object that lives in one place, keeps its data, and
does one thing at a time: a chat room, a shared document, a counter.
`durable.get("Room", name)` gives the one of that name, made the first time.

```elysium
/// Summary: A chat room.
durable class Room {
    func init() {
        this.sql.exec("CREATE TABLE IF NOT EXISTS lines (id INTEGER PRIMARY KEY, body TEXT)")
    }

    /// Summary: Keep a line; how many there are.
    func say(body: String) -> Int {
        this.sql.run("INSERT INTO lines (body) VALUES (?)", [body])
        this.alarm(60000)
        this.sql.table("lines").count()
    }

    /// Summary: A minute after the last line.
    func alarm() {
        this.storage.set("quiet", true)
    }

    /// Summary: Someone's WebSocket opened, said something or closed.
    func socket(ws: durable.Socket, event: String, text: String) {
        if event == "open" { ws.keep({"name": ws.query.name}) }
        if event == "message" {
            for other in this.sockets() { other.send(ws.kept().name + ": " + text) }
        }
    }
}

async func handle(req: Any) -> Any {
    if req.path == "/live" { return durable.connect("Room", "lobby", req) }
    {"lines": durable.get("Room", "lobby").say("hello")}
}

func main() {
    server.listen(8080, handle)
}
```

- `this.sql` is its own SQLite database (`damn guide sql`); `this.sql.batch([...])` runs several statements, all or none.
- `this.storage.get(key)`, `.set(key, value)`, `.delete(key)` and `.list(prefix)` keep plain data.
- `this.alarm(ms)` runs `func alarm()` that long from now; `this.alarm(nil)` cancels it.
- `func socket(ws, event, text)` hears `"open"`, `"message"` and `"close"`. `ws.keep(value)` and `ws.kept()` remember something about a socket, `this.sockets()` are the open ones.
- Fields are only memory: the object may sleep, and `init` runs again when it wakes. Start every field with a value.
- Call it from an `async func`, with plain data; the calls need no `await`.
- In a Cloudflare Worker (`--target worker`) it's a Durable Object. The build writes its binding and migration in `wrangler.toml`; `npx wrangler dev` there runs it on this computer. damn.json can name the class and give the migrations, to add to or take over a deployed Worker:

```json
"worker": {
  "durable": { "Room": { "class": "ChatRoom", "binding": "CHAT" } },
  "migrations": [{ "tag": "v1", "new_sqlite_classes": ["ChatRoom"] }]
}
```

- Everywhere else the objects live in the program's memory, for `damn run` and specs (`timer.settle()` runs the alarms).
