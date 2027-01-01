---
title: Components
description: .dnx UI files, state, props, children, events, timers and onAppear
modules: timer
---

# Components

UI goes in `.dnx` files. A `component` takes props in parentheses, which its users pass in as
attributes, and has `state`, which draws the view again when it changes. It draws its views in
`render`.

```elysium
component Badge(label: String, count: Int = 0, note: String?) {
    render {
        <Row spacing={6} align="center">
            <Text weight={600}>{label}</Text>
            <Text color="primary">"" + count</Text>
            <Text>{note ?? ""}</Text>
        </Row>
    }
}

component Panel(title: String, children: Views) {
    render {
        <Card padding={12} radius={8}>
            <Column spacing={8}>
                <Text heading={2}>{title}</Text>
                {children}
            </Column>
        </Card>
    }
}

component App {
    state count = 0
    state name = ""
    state ready = false

    render {
        <Panel title="Counter">
            <Badge label="Clicks" count={count} />
            <TextField value={name} placeholder="Your name" onChange={(v) -> { name = v }} />
            <Button label="Add one" onClick={count = count + 1} />
            <Button label="Reset" variant="danger" onClick={
                count = 0
                name = ""
            } />
            <Text onAppear={timer.after(1500, () -> { ready = true })}>{if ready { "Ready" } else { "Loading" }}</Text>
        </Panel>
    }
}
```

- A prop with a default (`count: Int = 0`) or an optional type (`note: String?`) may be left out. A function's last parameters may have defaults too (`func chunk(xs: [Int], size: Int = 1)`).
- `children: Views` takes the views written between the tags, and `{children}` puts them in.
- A handler with several statements spans several lines inside `onClick={ ... }`. There are no semicolons.
- `timer.after(ms, f)` runs `f` later, `timer.every(ms, f)` runs it again and again, and `timer.cancel(id)` stops it (in a spec, `timer.settle()` runs the waiting ones now). `onAppear` runs once, when the view first shows.
- `damn dev app.dnx` serves the app and reloads it on every save. See `damn guide layout` and `damn guide style`.
