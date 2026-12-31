---
title: Waiting and background work
description: async func, await, wait, spawn for busy work, timers
modules: timer
---

# Waiting and background work

An `async func` can wait without holding up the rest of the program.
- Inside one, these let other work go on while it waits:
  - `wait 100` (milliseconds);
  - an `http.*` call;
  - an `await` of another `async func`.
- Call an `async func` with `await`, from another `async func` or a test.
- A lambda inside an `async func` isn't async.

```elysium
async func load(name: String) -> String {
    wait 100
    return "data for " + name
}

func countPrimes(below: Int) -> Int {
    var n = 0
    for i in 2..below {
        var prime = true
        var d = 2
        while d * d <= i {
            if i % d == 0 { prime = false }
            d = d + 1
        }
        if prime { n = n + 1 }
    }
    n
}

async func main() {
    let task = spawn countPrimes(20000)
    print(await load("Den"))
    while !task.done() {
        wait 10
    }
    print(task.result())
}
```

- Async functions take turns: they don't run at the same moment, and each stops only at a wait.
- Work that keeps the processor busy goes in a `spawn`ed task, which runs a top-level function in the background.
- A task starts with a copy of what `env.set` gave before it, not of the program's variables: pass those as arguments.
  - `task.done()` says whether it has finished.
  - `task.result()` gives what it returned. Asking before `done()` is an error.
- In a UI, `timer.after(ms, f)` and `timer.every(ms, f)` run code later.
