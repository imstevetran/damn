---
title: Keeping data
description: storage between visits, records as JSON, caching with memcache
modules: storage, memcache.local, memcache.connect
---

# Keeping data

`storage.set(key, text)` and `storage.get(key)` (a `String?`) keep small
things between visits on every target: localStorage on the web,
shared_preferences on Flutter, and a file on computers and phones. Keep a
record as its `json.stringify`.

```elysium
func main() {
    let saved = storage.get("draft")
    let draft = if saved != nil { json.parse(saved ?? "{}") } else { {"title": "", "rooms": 0} }
    print(draft.rooms)
    storage.set("draft", json.stringify({"title": "Bouldin", "rooms": 3}))
    print(storage.has("draft"))
    storage.remove("draft")
}
```

- Writes go to the disk at once. Storage is for settings and drafts, not a database; a browser gives a site about 5 MB. For a database, see `damn guide sql`.
- `storage.session.get(key)`, `.set(key, text)` and `.remove(key)` last for this visit only: the browser's sessionStorage (one per tab), or the program's memory on other targets.
- `memcache.local(1000)` keeps up to 1000 values in memory for a number of seconds:
  - `cache.set(key, value, 60)` and `cache.get(key)`;
  - `cache.remember(key, 60, () -> slowWork())` works a value out once and keeps it.
- `memcache.connect("127.0.0.1:11211")` shares the cache through a memcached server, with the same calls.
