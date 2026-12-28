---
title: Screens and addresses
description: nav.path, Link, nav.go, nav.back, nav.match, popups and tabs
modules: nav, tabs
---

# Screens and addresses

Each screen has an address. `nav.path()` is the address shown (`"/"` at
first), and the render picks the screen to draw from it, with a plain `if` in the markup. On the web the path
is in the browser's address bar, so the back button and reloads work. Parts of
an address are encoded and decoded for you.

```elysium
component App {
    render {
        <Column padding={16} spacing={8}>
            <Row spacing={12}>
                <Link to="/">"Home"</Link>
                <Link to="/house/3">"Bouldin"</Link>
            </Row>
            if nav.match("/house/:id") != nil {
                <Text>{"House " + nav.match("/house/:id").id}</Text>
                <Button label="Back" onClick={nav.back()} />
            } else {
                <Button label="Open the first house" onClick={nav.go("/house/1")} />
            }
        </Column>
    }
}
```

- `nav.go(path)` goes to a screen, `nav.replace(path)` goes there without adding a history entry, and `nav.back()` comes back.
- `nav.match("/house/:id")` gives `{id: "3"}`, or `nil` when the path doesn't match. `nav.query()` gives the part after `?`.
- `nav.leave(url)` leaves the app for another site. `nav.popup(url, options, done)` opens a sign-in or payment window and gets its reply, which that window sends with `nav.reply(value)`.
- `tabs.send(message)` and `tabs.onMessage(f)` talk to the app's other open tabs and windows.
