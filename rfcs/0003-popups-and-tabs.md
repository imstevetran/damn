# RFC: popups that report back, and tabs that stay in step

- Start date: 2026-12-27
- Status: accepted; built for the web (popups, return addresses, state, `nav.reply`, `tabs`, the specs' simulations). Functions (async ones too) inside a component are built on every target, and the cover option on the web. Computers sign in through the system's browser and a loopback return address. Phones sign in through the system's sign-in sheet (iPhone) or browser (Android), returning to the app's own scheme; there the sheet itself is in front of the app, so no cover is drawn, and coming back to the app before finishing gives `err("closed")`.

## What it adds or changes

Two kinds of message between the places an app runs in, without
`postMessage`, origin checks or JSON parsing written by hand:

1. **A popup that reports back.** The app opens another site, such as a
   sign-in provider, a payment page or "connect your calendar", and waits
   until that site sends the user back to the app's own address. It then
   gets the address it came back to, decoded, and the popup closes.
2. **Tabs that stay in step.** A message sent from one tab (or window) of
   the app reaches its other tabs: signing out signs out everywhere, a cart
   or a draft changes everywhere.

```elysium
component SignIn {
    state who: String? = nil
    state problem: String? = nil

    async func connect() {
        // Where the provider sends the user back: this site's /signed-in on the
        // web, a loopback address on a computer, the app's own link on a phone.
        let back = nav.returnAddress("/signed-in")
        let r = await nav.popup("https://accounts.example.com/authorize", {"client_id": "abc", "redirect_uri": back}, {"width": 480, "height": 640})
        match r {
            case ok(address) => {
                who = address.query.code
                tabs.send({"signedIn": true})
            }
            case err(why) => { problem = why }        // "closed", "blocked" or "timed out"
        }
    }

    render {
        <Column spacing={8}>
            <Button label="Sign in with Example" onClick={connect()} />
            <Text>{who ?? problem ?? ""}</Text>
        </Column>
    }
}

func main() {
    tabs.onMessage((m) -> {
        if m.signedIn == false { nav.go("/") }        // another tab signed out
    })
}
```

## Popups

### The calls

| Call | What it does |
| --- | --- |
| `nav.returnAddress(path)` | The full address that comes back to `path` in this app, for a provider's `redirect_uri` (`String`). |
| `await nav.popup(url, query?)` | Opens `url`, with `query`'s keys and values encoded on, in a popup (the web) or the system's sign-in browser (phones, computers). It waits until the popup reaches an address under the path given to `nav.returnAddress`. Gives `ok({"path": ..., "query": {...}})`, decoded, or `err("closed")`, `err("blocked")` or `err("timed out")` (after 10 minutes; `nav.popupTimeout = 300` changes it). |
| `nav.popup(() -> url)` | The same, with the address worked out after the click (an `async` function). The popup opens at once, blank, so the browser doesn't block it, and is sent to the address when it's known. |
| `await nav.popup(url, query, {"width": 480, "height": 640, "cover": true})` | The same, with options: the popup's size, and whether to cover the app while it's open (`false` by default; text in place of `true` sets what the cover says). |
| `nav.reply(record)` | For a callback page that has to send more than its address (rare): called on the page the popup came back to, it hands `record` to the waiting `nav.popup` as `ok(record)` and closes the popup. |

### The popup's size

The third value's `width` and `height` give its size in points:
`{"width": 480, "height": 640}`. Either can be left out.
- **Without one,** it's 500 by 600. Providers design their sign-in and
  payment pages for about that, so most programs never give a size.
- **The web:** it's centred over the app's window (`window.open`'s `width`,
  `height`, `left` and `top`, worked out from `screenX`, `screenY`,
  `outerWidth` and `outerHeight`). A browser may keep it within the screen,
  or open a tab instead, as some phones' browsers always do; the flow is
  the same either way.
- **iPhones, Android phones and computers' system browsers** size their
  sign-in sheet, tab or window themselves, so the size is ignored there.
  It's a hint for the web, not a promise.
- **A size beyond the screen** is shrunk to fit it (the browser does this
  too), and a value under 200 is taken as 200, so the provider's page is
  never unusable.

### Covering the app while it's open (an option)

By default the app stays as it is while the popup is open: usable, and
drawn as the program draws it. `"cover"` in the third value covers it
instead:

```elysium
let r = await nav.popup(url, query, {"cover": true})
let paid = await nav.popup(url, query, {"width": 480, "cover": "Finish paying in the other window"})
```

- **What it shows:** a dimmed layer over the app, saying the sign-in (or
  payment) goes on in the other window, or the text given. It has two
  buttons: **Show it**, which brings the popup back in front
  (`popup.focus()`), and **Cancel**, which closes it, so `nav.popup` gives
  `err("closed")`.
- **Why a program would want it:** on the web a click on the app's window
  can hide the popup behind it. The cover keeps the user from thinking the
  app is stuck, and from starting a second sign-in. It goes when the popup
  gives its result.
- **Keyboard and screen readers:** the cover takes the keyboard's focus, so
  Tab moves between its two buttons, a screen reader reads it, and Escape
  cancels.
- **iPhones, Android and computers:** the system's sign-in sheet, Custom
  Tab or browser window is already in front of the app. The cover is drawn
  too, for when the user switches back to the app before finishing. **Show
  it** opens the sheet or tab again where the platform allows (a Custom Tab
  can be brought back; an `ASWebAuthenticationSession` that was dismissed
  has ended, and gives `err("closed")`).
- **Its colours** are the theme's (`background`, `text`, `primary`), as for
  any of the app's own views.

### Why it reads the address instead of sending a message

Providers send the user back by address (OAuth, OpenID Connect, Stripe,
Polar, PayPal and most others), with what matters in the query (`code`,
`state`, `checkout_id`). So the callback page needs no code of its own: the
waiting app reads where the popup came back to.
- **The web:** the popup is on the app's own origin when it arrives, so the
  opener may read its address. There's no `postMessage` and nothing a third
  site can forge.
- **Elsewhere:** it's how the platforms' own sign-in browsers work.

### Each target

- **The web:** `window.open` on the click, then a watch on the popup's
  address every 200 ms until it's on this origin under the return path
  (`err("closed")` if the user closes it). `nav.popup(() -> url)` opens
  `about:blank` on the click and sets the address after the function's
  `await`. If the browser still blocks it, the result is `err("blocked")`,
  and `nav.leave` is the way round (the same flow in this tab).
  `nav.returnAddress("/signed-in")` is `location.origin` plus the site's
  base plus the path. On a site that keeps screens in the hash, it's
  `origin/#/signed-in`, which providers that refuse fragments won't take,
  so the docs say to turn on `ui.browser.paths`.
- **iOS and macOS** (SwiftUI, Flutter): `ASWebAuthenticationSession`, with
  the callback as an https link (iOS 17.4 and macOS 14.4 match https
  callbacks) when the app has an associated domain, else the app's own
  scheme (`com.example.app:/signed-in`, which `elysium.json`'s app id
  gives, and the build registers).
- **Android** (Compose, Flutter): a Custom Tab, and the build adds an intent
  filter for the return address. The tab's result comes back to the
  activity, and `nav.popup` resolves.
- **Computers** (native, Flutter desktop): the system browser, and a
  loopback server on `127.0.0.1` with a free port, as RFC 8252 (OAuth for
  native apps) says. `nav.returnAddress` gives `http://127.0.0.1:<port>/signed-in`.
  The server answers that one address with a page saying "You can close
  this tab", then stops.
- **Node and boards:** `err("no browser here")`.
- **Specs:** `nav.simulatePopup({"path": "/signed-in", "query": {"code": "x"}})`
  makes the next `nav.popup` give that (or `nav.simulatePopup(nil)` for
  `err("closed")`).

### Security

- **Only this app's address counts.** A popup that goes elsewhere is still
  waited for; only a return to this app's own origin (or app link, or
  loopback port) ends the wait.
- **`state` is made for you.** `nav.popup` adds a random `state` to the
  query unless the call gives one, and refuses a return whose `state`
  differs, with `err("state differs")`. That's the CSRF check every OAuth
  guide asks for and most code forgets.
- **PKCE is left to the provider's own package.** It is part of a token
  exchange (a server's business), not of the popup.
- `nav.reply` on the web uses `postMessage` to `window.opener` with this
  origin as the target, and the opener checks the sender's origin and
  window.

## Tabs

| Call | What it does |
| --- | --- |
| `tabs.send(value)` | Sends a value (a record, a list, text, a number) to the app's other tabs and windows. Not to this one. |
| `tabs.onMessage(f)` | Runs `f(value)` for each value another tab sends. The components draw again afterwards, as after a timer. Several handlers run in the order given. |
| `tabs.count()` | How many tabs or windows of the app are open now, this one included (`Int`). |

- **The web:** `BroadcastChannel`, named after the app (its `elysium.json`
  name), so two Elysium apps on one origin don't hear each other. Values go
  as JSON, so what arrives is plain data: records, lists, text, numbers,
  `true`/`false`, `nil`. `tabs.count` is kept with a short hello and
  goodbye on the same channel.
- **Computers** (native, Flutter desktop): an app with several windows
  sends between them in its process. Two copies of the program are two
  apps; a later RFC could join them through a local socket.
- **Phones:** one window, so `tabs.send` reaches nothing and `tabs.count()`
  is 1. iPad multitasking with two windows of one app counts as two
  windows (SwiftUI scenes), when the app allows several.
- **Node and boards:** nothing to reach; `tabs.count()` is 1.
- **Specs:** `tabs.simulate(value)` runs the handlers as if another tab had
  sent it, and `tabs.sent()` lists what this program sent.
- **Storage stays as it is.** `storage.set` in one tab doesn't tell the
  others by itself; a program that wants that sends a message after it.
  The browser's `storage` event is what this replaces, with values instead
  of strings.

## Why

Nearly every real app with accounts or payments needs a popup that reports
back, and the usual hand-written versions get the security wrong. They take
`postMessage` from any origin, skip `state`, or block popups by opening them
after an `await`. Tabs falling out of step (signed out in one tab, still
signed in in another) is a common bug report.

## What it costs

- **New syntax:** none. These are calls on `nav` and a new `tabs` module.
- **Size:** about 2 KB of web runtime, included only when a program uses
  them.
- **On phones:** an Android build's activity has an intent filter for the
  app's scheme; an iPhone's sign-in sheet needs no registered scheme.

## Other ways

- **A general `message` module** (`postMessage` to any window, any
  origin): more power, but it's how the usual mistakes are made. The two
  safe uses come first. An embedding RFC (a `<Frame>` view, and an app
  embedded in someone else's page) can add messages to and from other
  origins, with the origin list from `ui.browser.domains`.
- **Redirect-only sign-in** (`nav.leave` and back): it already works, and it
  stays the fallback. A popup keeps the app's state (a half-filled form),
  which is why it's wanted.
- **Storage events for tabs:** strings only, and they only fire on change.

## Open questions

- Flutter web: `nav.popup` uses the same JavaScript as the web target,
  reached from Dart through `dart:js_interop`.
- A popup's place (other than centred over the app): left out until a
  program needs it.
