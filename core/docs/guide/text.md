---
title: Text and JSON
description: string methods, joining with +, json.parse and stringify, regex, bytes of text, dates
modules: json.parse, json.stringify, regex, string.toBytes, string.fromBytes, datetime.nowMs, datetime.format
---

# Text and JSON

- Text joins with `+`, and numbers join in too: `"Count: " + n`.
- Strings and lists have methods: `split`, `trim`, `toUpper`, `startsWith`, `contains`, `replace`, `toInt`, `map`, `filter`, `join` and more.
- `json.parse(text)` gives records and lists, and `json.stringify(value)` writes them.
- `regex.test`, `regex.match`, `regex.matchAll`, `regex.replace` and `regex.split` take the pattern first, then the text: `regex.replace("[0-9]+", text, "#")`.
- `string.toBytes(text)` gives UTF-8 bytes, and `string.fromBytes(bytes)` turns them back into text.
- `datetime.nowMs()` is the time in milliseconds, and `datetime.format(datetime.now(), "%Y-%m-%d")` writes a date (from seconds, which `datetime.now()` gives).

```elysium
func main() {
    let line = "  Ann, Bo ,Cy  "
    let names = line.trim().split(",").map((n) -> n.trim().toUpper())
    print(names.join(" / "))
    let n = "41".toInt() ?? 0
    print("Next: " + (n + 1))
    let record = json.parse("{\"rooms\": [\"Den\", \"Hall\"]}")
    print(record.rooms.length)
    print(json.stringify({"ok": true, "names": names}))
    print(regex.replace("[0-9]+", "a1b22c", "#"))
    print(string.toBytes("hé").length)
}
```
