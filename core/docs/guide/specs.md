---
title: Tests
description: spec blocks with it and expect, elysium test, testing UI state and controls
modules: timer
---

# Tests

Tests live beside the code, in `spec` blocks. Each `it` is one case, and
`expect` states what must be true. `elysium test app.ely` runs a file's specs
on Node, and `--target native` or `--target dart` runs them on another
target.

```elysium
/// Summary: The price with tax, in cents.
func withTax(cents: Int, percent: Int) -> Int {
    cents + cents * percent / 100
}

spec "withTax" {
    it "adds the tax" {
        expect withTax(1000, 8) == 1080
    }
    it "leaves a zero price alone" {
        expect withTax(0, 8) == 0
    }
}
```

- `elysium test src --changed` runs only the spec files whose specs use what changed: the functions, methods, components and types whose lines changed, followed through the calls across files. `--changed main` compares with another commit.
- `elysium impact src` lists those: what changed, what uses it, and the specs to run, one line per file (`--format json` for a record). After an edit, look again at what it names, and at nothing else.
- `elysium check app.ely` type-checks without building, and is quicker than a test run. Run it after every change.
- `elysium check --format short src/` checks a whole folder and gives one line per problem, with a fix where there is one.
- Specs can try controls without the devices: `input.simulate("pad:A", 1.0)`, then `input.tick(0.016)`.
- Specs don't wait for timers: `timer.settle()` runs the `timer.after` functions still waiting, in the order they're due, so a spec can check what they did.
- A spec on its own, without the code it tests, isn't checked.
