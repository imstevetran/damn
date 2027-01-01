---
title: "Damn for Python developers"
description: "Coming to Damn from Python: what feels familiar, what's different, side-by-side code, the mistakes you'll make, and how to bring PyPI packages and your own files over with damn add pypi: and damn port-py."
---

# Coming from Python

Damn reads plainly, like Python, and it even takes `and`, `or` and
`not(x)`. But it has braces where Python has a colon and indentation, and a
compiler that checks types before anything runs. The trade: you write a
type on each function's parameters, and in return the program that runs on
your laptop also runs as a web page, a phone app or a game, and most
`'NoneType' object has no attribute` errors show up before it runs, not in
production.

This page is for deciding whether that trade is worth it, and then getting
something real done by the end of the afternoon.

## Why you might like it

- **One language, every platform.** A script, a web service, a web page, an
  iOS and Android app, a desktop app and a game, from the same code. No
  Kivy-or-BeeWare-or-learn-Swift decision.
- **It's fast where Python isn't.** `damn build` compiles natively, through
  Rust and LLVM. The same file also runs on Node (`--target js`) while you
  try things.
- **Types, mostly inferred.** You annotate parameters and return values, as
  with type hints, but here they're checked on every build, not by an
  optional tool.
- **Familiar pieces.** `for x in xs`, ranges (`1...5`, `0..n`), lambdas,
  `and`/`or`, optionals that are your `Optional[str]` (`String?`), and tests
  that live next to the code.
- **PyPI still counts.** `damn add pypi:<package>` ports a pure-Python
  package to Damn, with its pytest tests, when its license allows.

What it doesn't do yet (the full list is [Known limitations](../limitations.md)):

- It's one maintainer, before 1.0. A minor release may still change the
  language; the changelog says what to write instead.
- The Python porter reads Python source. It doesn't port generators
  (`yield`), `async`, `with` (other than `pytest.raises`), most decorators,
  `match`, pytest fixtures, or standard modules other than `re`, `math`,
  `string` and `sys`. So the data-science stack (anything that leans on
  NumPy and its compiled code) isn't coming along.
- Whole numbers aren't unbounded as in Python: an `Int` is exact up to 2^53
  on the web and Node, 2^63 natively, and the program stops past that
  rather than give a wrong answer. `big` has whole numbers of any size and
  exact decimals.
- There's no REPL-and-notebook culture to lean on, and no step-by-step
  debugger yet. Servers run on one thread, with no HTTP/2.

## Your idiom, in Damn

| Python | Damn |
| --- | --- |
| `x = 1` | `let x = 1` (can't change) or `var x = 1` (can) |
| `def add(a: int, b: int) -> int:` | `func add(a: Int, b: Int) -> Int { a + b }` (the last expression is the result) |
| `lambda x: x * 2` | `(x) -> x * 2` |
| `None` | `nil` |
| `Optional[str]` | `String?` |
| `x if x is not None else "y"` | `x ?? "y"` |
| `a if cond else b` | `if cond { a } else { b }` (or `if cond then a else b`) |
| `True`, `False` | `true`, `false` |
| `and`, `or`, `not x` | `and`, `or`, `not(x)` (or `&&`, `\|\|`, `!x`) |
| `if items:` | `if items.length > 0` (no truthiness) |
| `count += 1` | `count = count + 1` |
| `7 // 2`, `7 / 2` | `7 / 2` is `3` for two `Int`s; `7.0 / 2.0` is `3.5` |
| `raise ValueError("no")` / `try: ... except ValueError as e:` | `throw "no"` in a `func ... throws`, then `try { } catch e { }` |
| A function that can fail | `-> Result<Int, String>`, giving `ok(v)` or `err(e)`; `?` passes the error up |
| `@dataclass class User: name: str` | `class User { let name: String }`, made with `User("Ann")` |
| `class Shape(Protocol)` / `ABC` | `interface Shape { func area() -> Float }`, and `class Square: Shape` |
| `{"name": "Ann", "age": 3}` | `{"name": "Ann", "age": 3}` (the same, read with `r.name`) |
| A dict that grows | `dict.create()`, `dict.set(d, k, v)`, `dict.get(d, k)`, `dict.keys(d)` |
| `d.get("k", "default")` | `json.get(d, "k") ?? "default"` |
| `[x * 2 for x in xs if x > 0]` | `xs.filter((x) -> x > 0).map((x) -> x * 2)` |
| `sorted(xs, key=lambda p: p.age)` | `xs.sorted((a, b) -> a.age - b.age)` |
| `sum(xs)`, `any(...)`, `all(...)` | `xs.reduce((a, b) -> a + b, 0)`, `xs.any(f)`, `xs.all(f)` |
| `xs[-1]` | `xs.last()` (an optional; `xs[-1]` is an error) |
| `for i in range(n):` | `for i in 0..n { }` (`0...n` includes `n`) |
| `f"{name} has {n}"` | `name + " has " + n` |
| `f"{x:.2f}"` | `locale.fixed(x, 2)` |
| `open("a.txt").read()` | `fs.readFile("a.txt")` (a `String?`: nil when it can't) |
| `json.loads`, `json.dumps` | `json.parse`, `json.stringify` |
| `async def` / `await asyncio.sleep(0.1)` | `async func` / `wait 100` (milliseconds) |
| `import util` / `from util import f` | `import "./util.dn" as util`, then `util.f()` |
| `if __name__ == "__main__":` | `func main() { }` |
| `sys.argv`, `argparse` | `env.args()`, `env.flags()` or the `cli` module |
| pytest's `def test_x(): assert ...` | `spec "..." { it "..." { expect a == b } }`, run with `damn test` |
| `pip install inflection` | `damn add pypi:inflection` |
| Flask's `@app.route("/users/<id>")` | `server.listen(8080, handle)` and `server.route("/users/:id", path)` |

## Side by side

### Count the words in a file

```python
from collections import Counter
import re

with open("notes.txt") as f:
    words = re.split(r"\s+", f.read().strip().lower())

for word, n in Counter(words).most_common(3):
    print(word, n)
```

```elysium
func main() {
    let text = fs.readFile("notes.txt")
    if text == nil {
        print("no notes.txt")
        return
    }
    let counts = dict.create()
    for word in regex.split("\\s+", text.trim().toLower()) {
        let seen: Int = if dict.has(counts, word) { dict.get(counts, word) } else { 0 }
        dict.set(counts, word, seen + 1)
    }
    let top = dict.keys(counts).sorted((a, b) -> {
        let ca: Int = dict.get(counts, a)
        let cb: Int = dict.get(counts, b)
        cb - ca
    })
    for word in top.slice(0, 3) {
        let n: Int = dict.get(counts, word)
        print(word + " " + n)
    }
}
```

With a `notes.txt` of "the cat sat / the dog sat on the cat":

```text
the 3
cat 2
sat 2
```

Yes, it's longer: there's no `Counter`. Two things to notice.
`fs.readFile` gives a `String?`, and after the `nil` check `text` is a
plain `String`. A `dict` holds `Any`, so you say what you expect back
(`let n: Int = ...`).

### Filter, sort, transform

```python
from dataclasses import dataclass

@dataclass
class Person:
    name: str
    age: int

people = [Person("Ann", 34), Person("Bo", 17), Person("Cy", 25)]
adults = [p.name for p in people if p.age >= 18]
print(adults)
youngest = sorted(people, key=lambda p: p.age)[0]
print(f"{youngest.name} is {youngest.age}")
squares = [n * n for n in range(1, 6)]
print(squares)
print(sum(squares))
```

```elysium
class Person {
    let name: String
    let age: Int
}

func main() {
    let people = [Person("Ann", 34), Person("Bo", 17), Person("Cy", 25)]
    let adults = people.filter((p) -> p.age >= 18).map((p) -> p.name)
    print(adults)
    let youngest = people.sorted((a, b) -> a.age - b.age)[0]
    print(youngest.name + " is " + youngest.age)
    let squares = (1...5).map((n) -> n * n)
    print(squares)
    print(squares.reduce((a, b) -> a + b, 0))
}
```

```text
["Ann", "Cy"]
Bo is 17
[1, 4, 9, 16, 25]
55
```

A class with fields and no `init` is a dataclass already: you make one by
giving the fields in order.

### None, defaults and errors

```python
def read_age(text: str) -> int:
    try:
        n = int(text.strip())
    except ValueError:
        raise ValueError(f"not a whole number: {text}")
    if n < 0:
        raise ValueError("an age can't be negative")
    return n

settings = {"theme": "dark"}
print(settings.get("theme", "light") + ", " + settings.get("language", "en"))
for text in ["42", "forty", "-3"]:
    try:
        print(f"age {read_age(text)}")
    except ValueError as e:
        print(f"error: {e}")
```

```elysium
/// Summary: The age typed in a form, or why it isn't one.
func readAge(text: String) throws -> Int {
    let n = text.trim().toInt()
    if n == nil {
        throw "not a whole number: " + text
    }
    if n < 0 {
        throw "an age can't be negative"
    }
    n
}

func main() {
    let settings = {"theme": "dark"}
    let theme = json.get(settings, "theme") ?? "light"
    let lang = json.get(settings, "language") ?? "en"
    print(theme + ", " + lang)
    for text in ["42", "forty", "-3"] {
        try {
            print("age " + readAge(text))
        } catch e {
            print("error: " + e)
        }
    }
}
```

```text
dark, en
age 42
error: not a whole number: forty
error: an age can't be negative
```

`throws` is part of the function's type. Call `readAge` outside a `try`,
from a function that isn't `throws` itself, and it doesn't compile. If you
prefer errors as values, return a `Result` instead (`ok(n)` or `err("...")`).

### A Flask-style service

```python
from flask import Flask, jsonify, abort

app = Flask(__name__)
books = [{"id": "1", "title": "Dune"}, {"id": "2", "title": "Emma"}]

@app.route("/books")
def all_books():
    return jsonify(books)

@app.route("/books/<id>")
def one_book(id):
    book = next((b for b in books if b["id"] == id), None)
    return jsonify(book) if book else abort(404)

app.run(port=8080)
```

```elysium
let books = [
    {"id": "1", "title": "Dune"},
    {"id": "2", "title": "Emma"}
]

/// Summary: The reply to one request: a record is sent as JSON, nil is a 404.
func handle(req: Any) -> Any {
    let path: String = req.path
    if path == "/books" {
        return books
    }
    let m = server.route("/books/:id", path)
    if m != nil {
        let id: String = m.id
        return books.find((b) -> b.id == id)
    }
    nil
}

func main() {
    server.listen(8080, handle)
}
```

`damn run books.dn` serves it on this computer. To serve other machines,
`server.listen({"port": 8080, "host": "0.0.0.0"}, handle)`. More in the
[server guide](../guide/server.md).

## Gotchas for Python developers

- **Braces, not indentation.** Blocks are `{ ... }`. Indent anyway: `damn fmt`
  lays files out the one way.
- **No truthiness.** `if items:` and `if name:` don't compile. Write
  `items.length > 0`, `name != ""`, `x != nil`.
- **No `x if c else y`.** Write `if c { x } else { y }`.
- **No comprehensions.** Chain `filter` and `map`.
- **`7 / 2` is `3`.** Two `Int`s divide as whole numbers, toward zero:
  `-7 / 2` is `-3`, where Python's `//` gives `-4`. Write `7.0 / 2.0`, or
  `n.toFloat()`, for `3.5`. And `//` starts a comment.
- **No negative indexes or slices like `xs[1:3]`.** Use `xs.last()`,
  `xs.slice(1, 3)`, `s.substring(1, 3)`.
- **No `+=`.** `total = total + x`.
- **Parameters need types.** `def f(a, b=2)` is `func f(a: Int, b: Int = 2)`.
  A default is a value written out, so Python's shared `b=[]` trap isn't
  there. No keyword arguments or `**kwargs`.
- **Record keys are quoted, like a dict's**, and you read them as fields:
  `r.name`. A record's keys are fixed; for a table that grows, use `dict`.
- **`match` arms start with `case`**, and must cover every case
  (`case _ =>` for the rest).
- **One `nil`, and it's checked.** You can't call `.trim()` on a `String?`
  until you've checked it, or given a default: `(name ?? "").trim()`.
- **No f-strings.** Join with `+`; numbers join in by themselves.
- **Modules are lowercase and built in:** `json.parse`, `math.sqrt`,
  `fs.readFile`, with no `import` for the standard ones.
- **No bit operators.** `bits.and(a, b)`, `bits.or`, `bits.shiftLeft(a, n)`.
- **Public functions want a `/// Summary:` comment**: your docstring, on
  the line above.

## Bringing your code over

**PyPI packages.** Run `damn add` with `pypi:` in front:

```sh
damn add pypi:inflection
```

It fetches the package's source from PyPI (the sdist, with its tests),
checks its license, ports it into your project and runs its pytest tests,
now as `spec` blocks. The output says how to import it and which functions
throw. Ports are offered back to the Damn registry as a pull request with
only that package; `--private` keeps one local.

**Your own files.** `damn port-py file.py` ports one file (a `test_*.py`
file's tests become `spec` blocks), and `damn port <folder>` ports a whole
package with a `pyproject.toml`, `setup.py` or `setup.cfg`. The port keeps
Python's meaning on every target through a `py` helper module: truthiness,
`//` rounding down, negative indexes, f-string formatting, Python's
exception classes. So it runs the same, but it reads like a port. For code
you'll keep working on, port it, run its specs, and rewrite the parts you
touch into plain Damn. [Porting](../PORT.md) has the full table of what
ports and what stops the port.

## Next steps

- `npm install -g damn-lang`, then `damn new cli my-tool` (or `app`, `web`,
  `game`, `server`, `service`). [What do you want to make?](../build.md)
- Try it without installing anything: the [playground](../play/).
- Start from something that works: the [templates](../templates/).
- The short guides, one topic each: [guide](../guide/).
- The whole language on one page: [the compact guide](../ai.md), then
  [SYNTAX](../SYNTAX.md) when you want every detail.
