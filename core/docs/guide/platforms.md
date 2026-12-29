---
title: Targets and platforms
description: building for the web, phones, desktop and boards, release builds, expect and actual, compat
modules: env.args, env.flags, env.get
---

# Targets and platforms

One source file builds for every target, and prints the same output on each.

```sh
elysium run app.dn                            # natively (Node when Rust isn't installed)
elysium build --target web app.dnx -o site/   # a web page
elysium build --target flutter app.dnx -o app/
elysium run --target swiftui app.dnx          # native iOS UI in the Simulator
elysium build --target webgpu game.dn -o out/ # a game as a WebGPU page
elysium build --release --target web app.dnx -o site/   # optimized, with no dev tools
elysium compat app.dn                         # which platforms it runs on, and what stops the others
```

- `damn targets` lists the targets.
- A call a target can't make is refused when you build for it, with a message saying why.
- Something that differs between platforms is declared once with `expect func`. Each target then gets an `actual(js)` or `actual(native)` body. Keep that part small.

```elysium
expect func greeting() -> String

actual(js) func greeting() -> String {
    "hello from JavaScript"
}

actual(native) func greeting() -> String {
    "hello from native code"
}

func main() {
    print(greeting())
    print(env.args())
}
```

- `env.args()` and `env.flags()` read the command line. `damn run tool.dn -- notes.txt -v` passes the arguments after `--`.
- A device's needs, `needs` and `when has`, are in `damn guide hardware`.
