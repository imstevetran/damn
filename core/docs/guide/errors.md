---
title: Errors
description: Result with ok and err, the ? operator, throws, and try / catch
modules:
  - app
---

# Errors

A function that can fail returns a `Result<T, E>`: `ok(value)` or
`err(reason)`, both lowercase. `?` after a call passes the error up to the
caller. `match` reads a Result with `case ok(v)` and `case err(e)`.

```elysium
/// Summary: Half of an even number; an error for an odd one.
func half(n: Int) -> Result<Int, String> {
    if n % 2 == 0 { ok(n / 2) } else { err("odd") }
}

/// Summary: A quarter of a number, when it halves twice.
func quarter(n: Int) -> Result<Int, String> {
    let h = half(n)?
    half(h)
}

func main() {
    match quarter(12) {
        case ok(q) => print("a quarter is " + q)
        case err(why) => print("no: " + why)
    }
    print(quarter(6))
}
```

A function that throws says `throws` before its return type, and its callers either handle the error
with `try` / `catch` or say `throws` too:

```elysium
/// Summary: The number in a text; an error when there isn't one.
func number(text: String) throws -> Int {
    let n = text.toInt()
    if n == nil {
        throw "not a number: " + text
    }
    n ?? 0
}

func main() {
    try {
        print(number("41") + 1)
        print(number("x"))
    } catch e {
        print("caught " + e)
    }
}
```

- `http.*` and `fs.*` give `nil` when they fail instead of throwing, so check with `?? default` or `!= nil`.
- A library ported with `elysium add` lists the functions that throw. Call those inside `try`.

## Errors nothing caught

`app.onError(f)` tells `f` of each error that nothing caught: a panic (an
index past the end of a list, a failed `assert`) or a `throw` with no
`catch`, in `main`, a click, a timer or an `async` function. It gets a
record `{type, message, file, line}`: `type` is `"panic"` or `"thrown"`,
and `file` and `line` are nil where they aren't known (in a browser). The
error is still printed, and an app goes on, so a handler can show it or
send it to an error-reporting service.

```elysium
func main() {
    app.onError((e) -> {
        print("told: " + e.type + ": " + e.message)
    })
    let xs = [1, 2, 3]
    timer.after(10, () -> { print(xs[5]) })
}
```

It works on the web (the window's `error` and `unhandledrejection`), on
Node, natively and in Flutter apps (Flutter's own error handlers too).
