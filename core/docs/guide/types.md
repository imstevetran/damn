---
title: Types, records, classes and enums
description: Int, Float, String, Bool, lists, records, optionals, enums with data, classes and interfaces
modules:
---

# Types, records, classes and enums

- Numbers are `Int` (exact up to 2^53 on every target) and `Float`; text is `String`, and `Bool` is `true` or `false`.
- `[Int]` is a list and `T?` an optional: `nil` or a `T`. `a ?? b` gives `b` when `a` is nil. There is no `null` or `undefined`.
- A record is written with quoted keys, `{"name": "Ann", "age": 3}`, and its fields are read with `r.name`.
- `let` can't change and `var` can. A local's type comes from its value, and `let n: Int = 3` writes it out.
- An enum's cases can carry data, and `match` must handle every case. Each arm starts with `case`.
- An interface lists methods without bodies, and a class names the interfaces it meets: `class Square: Shape`.

```elysium
enum Shape { Circle(r: Float), Square(side: Float) }

interface Named {
    func label() -> String
}

class Room: Named {
    let name: String
    var width: Float

    func label() -> String {
        name + " (" + width + " m)"
    }
}

/// Summary: The area of a shape.
func area(s: Shape) -> Float {
    match s {
        case Circle(r) => 3.14 * r * r
        case Square(side) => side * side
    }
}

func main() {
    let kitchen = Room("Kitchen", 3.5)
    kitchen.width = 4.0
    print(kitchen.label())
    let found: Int? = nil
    print(found ?? 0)
    print(area(Square(2.0)))
    let rooms = [{"name": "Den", "size": 12}, {"name": "Hall", "size": 6}]
    print(rooms.filter((r) -> r.size > 8).map((r) -> r.name))
}
```

- There's no `?:` ternary. `if` is an expression: `let label = if n > 5 { "big" } else { "small" }`.
- `&&` and `||` take only Bools, because nothing is "truthy". Write `x != nil`, `s != ""` or `xs.length > 0`.
- Every public function has a `/// Summary:` comment.
