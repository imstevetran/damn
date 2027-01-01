---
title: "Damn for JavaScript and TypeScript developers"
description: "Coming to Damn from JavaScript or TypeScript: what feels familiar, what's different, side-by-side code, the mistakes you'll make, and how to bring npm packages and your own files over with damn add and damn port-js."
---

# Coming from JavaScript or TypeScript

You already know most of Damn. It has `let`, arrow-ish lambdas,
`map`/`filter`/`reduce`, `async`/`await`, `??` and objects that look like
JSON. What it takes away is mostly the stuff you've learned to be careful
around: `null` *and* `undefined`, truthiness, `this`, and the build config.

This page is for deciding whether it's worth it, and then being useful in
it by the end of the afternoon.

## Why you might like it

- **One codebase, every screen.** The same `.dnx` components build as a web
  page (JavaScript and the DOM), a Flutter app for iOS and Android, or a
  native SwiftUI or Jetpack Compose app. The same `.dn` logic runs on Node,
  natively (through Rust and LLVM), or as a Cloudflare Worker. Games run
  natively, in the browser on WebGPU, and on phones.
- **The web target is your world.** `damn build --target web` writes plain
  HTML and JavaScript. `damn dev app.dnx` serves it and reloads on save.
- **Types without the ceremony.** The compiler checks every value, but
  works out a local's type from its value. You write types on function
  parameters and return values, and that's about it.
- **One "nothing".** There's `nil`, and a type that may be nil says so
  (`String?`). The compiler won't let you read it before you've checked.
- **npm still counts.** `damn add <npm package>` ports a package to Damn
  on the spot, with its own tests, when its license allows.

What it doesn't do yet (the full list is [Known limitations](../limitations.md)):

- It's one maintainer, before 1.0. A minor release may still change the
  language; the changelog says what to write instead.
- An `Int` on the web and Node is a JavaScript number, so it's exact only
  up to 2^53. Past that the program stops rather than lie. Use `big` for
  more.
- Not every npm package ports. Code that needs a browser's or Node's own
  API (`XMLHttpRequest`, `FileReader`, streams) is left out of the port,
  and tagged templates don't port yet. See [Porting](../PORT.md).
- You can't `import` an npm package as it is, and you can't drop JSX or a
  React component library into a `.dnx` file.
- Servers run on one thread, with no HTTP/2. There's no step-by-step
  debugger yet.

## Your idiom, in Damn

| JavaScript / TypeScript | Damn |
| --- | --- |
| `const x = 1` | `let x = 1` (can't change) |
| `let x = 1` | `var x = 1` (can change) |
| `function add(a, b) { return a + b }` | `func add(a: Int, b: Int) -> Int { a + b }` (the last expression is the result) |
| `(x) => x * 2` | `(x) -> x * 2` |
| `null`, `undefined` | `nil`, one of them |
| `string \| undefined` | `String?` |
| `a ?? b` | `a ?? b` (the same) |
| `cond ? a : b` | `if cond { a } else { b }` |
| `if (items.length)` | `if items.length > 0` (no truthiness) |
| `===` | `==` (and both sides must be one type) |
| `x += 1`, `x++` | `x = x + 1` |
| `throw new Error("no")` / `try { } catch (e) { }` | `throw "no"` in a `func ... throws`, then `try { } catch e { }` |
| A function that can fail | `-> Result<Int, String>`, giving `ok(v)` or `err(e)`; `?` passes the error up |
| `interface Shape { area(): number }` | `interface Shape { func area() -> Float }` |
| `class Square implements Shape` | `class Square: Shape { let side: Float ... }` |
| `{ name: "Ann", age: 3 }` | `{"name": "Ann", "age": 3}` (keys quoted) |
| `new Map()` | `dict.create()`, then `dict.set(d, k, v)`, `dict.get(d, k)` |
| `xs.map(f).filter(g)` | `xs.map(f).filter(g)` (also `find`, `any`, `all`, `reduce(f, start)`, `sorted(cmp)`) |
| `` `Hi ${name}, ${n} new` `` | `"Hi " + name + ", " + n + " new"` |
| `async function` / `await` | `async func` / `await` |
| `setTimeout(f, 500)` | `timer.after(500, f)` (also `timer.every`, `timer.cancel`) |
| `await sleep(100)` | `wait 100` |
| `JSON.parse`, `JSON.stringify` | `json.parse`, `json.stringify` |
| `console.log(x)` | `print(x)` |
| `import { f } from "./util.js"` | `import "./util.dn" as util`, then `util.f()` |
| Jest's `describe` / `it` / `expect` | `spec "..." { it "..." { expect a == b } }`, run with `damn test` |
| `npm install ms` | `damn add ms` |
| `fetch(url)` | `http.get(url)` (a `String?`: nil when it fails) or `http.fetch(...)` |
| Express's `app.get("/users/:id", ...)` | `server.listen(8080, handle)` and `server.route("/users/:id", path)` |

## Side by side

### Clean up a list of names

```js
const raw = "  ann, BO ,, cy  ";
const names = raw.split(",")
  .map(n => n.trim())
  .filter(n => n)
  .map(n => n[0].toUpperCase() + n.slice(1).toLowerCase());
console.log(names.join(", "));
console.log(`Found ${names.length} names`);
```

```elysium
func main() {
    let raw = "  ann, BO ,, cy  "
    let names = raw.split(",")
        .map((n) -> n.trim())
        .filter((n) -> n != "")
        .map((n) -> n.substring(0, 1).toUpper() + n.substring(1, n.length).toLower())
    print(names.join(", "))
    print("Found " + names.length + " names")
}
```

```text
Ann, Bo, Cy
Found 3 names
```

`.filter(n => n)` leaned on an empty string being falsy. Damn has no
falsy: say what you mean, `n != ""`.

### Total orders per customer

```js
const orders = [
  { customer: "Ann", cents: 1250 },
  { customer: "Bo", cents: 800 },
  { customer: "Ann", cents: 300 },
];
const totals = new Map();
for (const o of orders) {
  totals.set(o.customer, (totals.get(o.customer) ?? 0) + o.cents);
}
for (const [name, cents] of totals) {
  console.log(`${name}: ${(cents / 100).toLocaleString("en-US", { style: "currency", currency: "USD" })}`);
}
console.log(`${orders.filter(o => o.cents > 500).length} orders over $5`);
```

```elysium
func main() {
    let orders = [
        {"customer": "Ann", "cents": 1250},
        {"customer": "Bo", "cents": 800},
        {"customer": "Ann", "cents": 300}
    ]
    let totals = dict.create()
    for o in orders {
        let name: String = o.customer
        let cents: Int = o.cents
        let before: Int = if dict.has(totals, name) { dict.get(totals, name) } else { 0 }
        dict.set(totals, name, before + cents)
    }
    for name in dict.keys(totals) {
        let cents: Int = dict.get(totals, name)
        print(name + ": " + locale.currency(cents.toFloat() / 100.0, "USD"))
    }
    let big = orders.filter((o) -> o.cents > 500).length
    print(big + " orders over $5")
}
```

```text
Ann: $15.50
Bo: $8.00
2 orders over $5
```

A `dict` holds values of any type (`Any`), so you say what you expect when
you read one back: `let cents: Int = dict.get(totals, name)`.

### Read a setting that might be wrong

```js
function parsePort(text) {
  const n = Number.parseInt(text.trim(), 10);
  if (Number.isNaN(n)) throw new Error(`not a number: ${text}`);
  if (n < 1 || n > 65535) throw new Error(`out of range: ${n}`);
  return n;
}

for (const text of ["8080", "eighty", "70000"]) {
  try {
    console.log(`listening on ${parsePort(text)}`);
  } catch (e) {
    console.log(`bad port, ${e.message}`);
  }
}
```

```elysium
/// Summary: A port number from text, or why it isn't one.
func parsePort(text: String) -> Result<Int, String> {
    let n = text.trim().toInt()
    if n == nil {
        return err("not a number: " + text)
    }
    if n < 1 || n > 65535 {
        return err("out of range: " + n)
    }
    ok(n)
}

func main() {
    for text in ["8080", "eighty", "70000"] {
        match parsePort(text) {
            case ok(port) => print("listening on " + port)
            case err(why) => print("bad port, " + why)
        }
    }
    let fromEnv = env.get("PORT") ?? "3000"
    print(parsePort(fromEnv))
}
```

```text
listening on 8080
bad port, not a number: eighty
bad port, out of range: 70000
ok(3000)
```

`toInt()` gives an `Int?`. After `if n == nil { return ... }` the compiler
knows `n` is a plain `Int`, so `n < 1` is fine. Forget the check and it's a
compile error, not a `NaN` at 2 a.m.

### A React component

```jsx
function Groceries() {
  const [items, setItems] = useState([]);
  const [draft, setDraft] = useState("");
  const add = () => {
    if (draft.trim()) {
      setItems([...items, draft.trim()]);
      setDraft("");
    }
  };
  return (
    <div>
      <input value={draft} onChange={e => setDraft(e.target.value)} />
      <button onClick={add}>Add</button>
      {items.map(item => <p key={item}>• {item}</p>)}
      <p>{items.length} to buy</p>
    </div>
  );
}
```

```elysium
component Groceries {
    state items: [String] = []
    state draft = ""

    render {
        <Column spacing={8} padding={16}>
            <Row spacing={8}>
                <TextField value=draft grow={1} />
                <Button label="Add" onClick={
                    if draft.trim() != "" {
                        items = items.concat([draft.trim()])
                        draft = ""
                    }
                } />
            </Row>
            for item in items {
                <Text>{"• " + item}</Text>
            }
            <Text>{items.length + " to buy"}</Text>
        </Column>
    }
}
```

`state` is `useState` without the setter: assign to it and the view draws
again. `value=draft` binds the field both ways. A `for` goes straight in
the markup, with no `key`. Save it as `groceries.dnx`, then
`damn dev groceries.dnx` for the web, or
`damn build --target flutter groceries.dnx -o app/` for phones. More in [UI](../UI.md).

## Gotchas for JavaScript developers

- **`let` is `const`.** Damn's `let` can't change; `var` can. It's the
  opposite of what your fingers expect, and the compiler will tell you.
- **No ternary.** `if` is an expression: `let label = if n > 5 { "big" } else { "small" }`.
- **No truthiness.** `&&`, `||` and `if` take only `Bool`s. Write
  `x != nil`, `s != ""`, `xs.length > 0`.
- **No `?.`.** Don't reach for optional chaining: check (`if user != nil { ... }`)
  or give a default (`(name ?? "").trim()`). Inside the check, the value is
  a plain one.
- **Quoted keys.** `{"name": n}`, not `{name: n}`. You read it as `r.name`.
- **No template literals.** Join with `+`; numbers join in by themselves:
  `"Count: " + n`.
- **Whole numbers stay whole.** `7 / 2` is `3` when both are `Int`s. Write
  `7.0 / 2.0`, or `n.toFloat()`, for `3.5`.
- **No `+=` or `++`.** `count = count + 1`.
- **No semicolons.** A statement ends at the line. A handler with several
  statements is a block over several lines: `onClick={` ... `}`.
- **`match`, not `switch`.** Each arm starts with `case`, and every case
  must be handled (`case _ =>` for the rest).
- **No bit operators.** `bits.and(a, b)`, `bits.or`, `bits.xor`,
  `bits.shiftLeft(a, n)`.
- **Parameters have types.** `func f(a: Int, b: Int = 2)`, and `f(1)` leaves
  `b` out. A default is a value written out; for one worked out, take
  `b: Int? = nil` and use `b ?? a * 2` inside.
- **`reduce` takes the function first:** `xs.reduce((a, b) -> a + b, 0)`.
- **Modules are lowercase:** `json.parse`, `math.sqrt`, not `JSON.parse`.
- **In markup, a value goes in braces:** `<Text>{label}</Text>`. Text that
  starts with a quote is an expression: `<Text>"Count: " + count</Text>`.
- **Public functions want a `/// Summary:` comment.** It's how the docs
  and the coding agents know what they do.
- **A few words are taken.** `todo` is one; the error tells you and offers
  `todo_`.

## Bringing your code over

**npm packages.** Run `damn add` and keep going:

```sh
damn add date-fns
```

It takes the package from the Damn registry if someone already ported it.
Otherwise it fetches it from npm, checks its license, ports it (its
dependencies and its tests too) and runs the tests. The output says how to
import it and which functions throw. Ports are offered back to the registry
as a pull request with only that package; `--private` keeps one local.

A private package works too: `damn add github:me/my-lib --private` fetches the
repository with git's own sign-in and never shares it.
[Libraries](../guide/packages.md#private-packages-and-git-repositories) has the rest.

**Your own files.** `damn port-js file.ts` ports one TypeScript or
JavaScript file (a `.jsx` or `.tsx` becomes a UI file), and
`damn port <folder>` ports a whole package with a `package.json`, tests
and all. A package port keeps JavaScript's meaning (its `null`, its
truthiness) through a small `js` helper module, so it runs the same, but it
reads like a port. For code you'll keep working on, port it, check it with
`damn check`, and tidy it into plain Damn as you touch it.
[Porting](../PORT.md) lists what ports today and what doesn't.

## Next steps

- `npm install -g damn-lang`, then `damn new web my-site` (or `app`,
  `game`, `cli`, `server`). [What do you want to make?](../build.md)
- Try it without installing anything: the [playground](../play/).
- Start from something that works: the [templates](../templates/).
- The short guides, one topic each: [guide](../guide/).
- The whole language on one page: [the compact guide](../ai.md), then
  [SYNTAX](../SYNTAX.md) when you want every detail.
