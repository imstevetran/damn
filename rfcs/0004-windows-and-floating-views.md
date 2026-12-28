# RFC: more windows, and views that float over other apps

- Start date: 2026-12-27
- Status: accepted; step 1 built: `screen.openWindow`, `windows`, `closeWindow` and `simulateWindows` on every target, opening windows on the web (elsewhere it goes to the path in the one window, for now). Step 2 built: `<Float>`, floating in a Document Picture-in-Picture window on the web; elsewhere `onUnavailable` runs. Still to build: native and Flutter windows (each needs its own copy of the app's state), floating natively (Android picture-in-picture, a computer's window kept on top, iPhone Live Activities), and `screen.floating()` for specs.

## What it adds or changes

Two things an app can ask for. Neither is on by default: an app has one
window, drawn in place, until it asks.

1. **Another window of the app**, showing one of its screens: a document
   beside another, a chat beside a map. It's a window on computers, a tab
   or window on the web, a second scene on an iPad, and a window beside the
   app in Android's split screen or free windows. On an iPhone, which shows
   one app window at a time, the screen is shown in the app's own window
   instead, and the call says so.
2. **A view that floats**: a small window that stays on screen while the
   user does something else, such as a call, a timer, a delivery's progress
   or a video. Each platform has its own way, and Elysium uses each one's.

```elysium
component Trip {
    state floating = false
    state minutes = 12

    render {
        <Column spacing={8}>
            <Button label="Open the map in a new window" onClick={screen.openWindow("/map", {"width": 800, "height": 600})} />
            <Button label="Keep the arrival time on screen" onClick={floating = true} />
            <Float open={floating} width={220} height={120} onClose={floating = false}>
                <Column padding={12}>
                    <Text weight={600}>"Arriving"</Text>
                    <Text size={28} tabular={true}>{minutes + " min"}</Text>
                </Column>
            </Float>
        </Column>
    }
}
```

## More windows

| Call | What it does |
| --- | --- |
| `screen.openWindow(path, options?)` | Opens another window of the app at `path` (one of its screens: the router's route, or what `nav.path()` reads there). Gives `true`, or `false` where the platform shows one window (then it goes to `path` in this one, as `nav.go`). |
| `options` | `{"width": 800, "height": 600}` for its size where windows have one (computers, the web, Android's free windows); `"beside": true` to ask for split screen next to this one (iPad, Android). |
| `screen.windows()` | How many windows of the app are open (the same count as `tabs.count()`, RFC 0003). |
| `screen.closeWindow()` | Closes this window (not the last one on a phone). |

- **Each window is the app again:** its own state and screens, sharing the
  app's storage. The windows talk through `tabs.send` and `tabs.onMessage`
  (RFC 0003).
- **Computers** (native, Flutter desktop): a new window of the program,
  through the window library the target already uses (winit natively;
  Flutter's multi-window support on desktop).
- **The web:** `window.open` of the app's own address for `path`. A popup
  with `width` and `height` given, else a new tab. Like any `window.open`,
  it must come from a click.
- **iPad** (SwiftUI, Flutter): `UIApplication.requestSceneSessionActivation`,
  with the path in the scene's activity. The build turns on
  `UIApplicationSupportsMultipleScenes` when a program calls `openWindow`.
- **iPhone:** `false`; it goes to `path` in the one window.
- **Android** (Compose, Flutter): a new task of the app's activity with
  `FLAG_ACTIVITY_NEW_DOCUMENT`, and `FLAG_ACTIVITY_LAUNCH_ADJACENT` when
  `beside`. It shows beside the app in split screen or as a free window,
  where the device does that, and the system may refuse it on a phone in
  one-app mode, giving `false`.
- **Specs:** `screen.simulateWindows(false)` makes `openWindow` act as on an
  iPhone, and the specs see where it went.

## Floating views

`<Float open={on} width={220} height={120} onClose={...}>` holds views,
like any view. While `open` is false it draws nothing. While it's true its
views are drawn in a small window that stays on screen over the app, and
over other apps where the platform allows. It isn't drawn where the
`<Float>` is written. The views keep their component's state and draw
again when it changes. `onClose` runs when the user closes the floating
window, and the program sets `open` back to false.

| Target | What floats | What it can show |
| --- | --- | --- |
| **The web** | A Document Picture-in-Picture window (Chrome and Edge 116+): always on top, over every app | Any views |
| **Computers** | A small window with no title bar, kept on top (`always on top`), placed in a corner of the screen; the user can move it | Any views |
| **Android** | Picture-in-picture: the app's window shrinks to a corner and shows the `<Float>`'s views over other apps | Any views (no controls that need taps beyond PiP's own actions) |
| **iPhone and iPad** | A Live Activity: on the Lock Screen and in the Dynamic Island | Text, pictures, progress bars and timers (what ActivityKit draws); refused at build time for other views |

- **Where it can't float,** `onUnavailable` runs (if given) and nothing is
  drawn: Safari and Firefox (no Document Picture-in-Picture), an Android
  device or user with picture-in-picture turned off, an iPhone with Live
  Activities off, and Node or boards.
- **On iPhones** a floating view is a summary the system draws, not a live
  window. Its values are sent to the system when they change, and the
  system limits how often. `<Float>`'s views are checked at build time for
  `--target swiftui` (and Flutter on iOS), so a button in it is an error
  that says why. A `<Float lockScreen={false}>` shows only in the Dynamic
  Island.
- **Over other apps on Android, without picture-in-picture**
  (`SYSTEM_ALERT_WINDOW`, "display over other apps", like chat heads) is
  left out. It needs the user to turn on a special permission in Settings,
  Google Play restricts it, and picture-in-picture covers the uses that
  pass review. A later RFC can add it as `<Float overApps={true}>` if a
  real app needs it.
- **Size:** `width` and `height` are a request. Picture-in-picture keeps an
  aspect ratio within the system's limits (Android: between 1:2.39 and
  2.39:1), and Live Activities have the system's fixed sizes.
- **Specs:** `screen.floating()` gives what the open `<Float>` shows (its
  views, as a screen spec reads views), so a spec can check it without a
  platform.

## Home-screen widgets

Widgets on the home screen (WidgetKit on iOS, App Widgets on Android) are
views the system draws from a timeline, not windows. They're a third kind,
with their own limits on what they show and how often they update. They
belong in their own RFC, reusing `<Float>`'s rule of "the views the
platform can draw, checked at build time".

## Why

- **More windows** is how people work on iPads, computers and Android
  tablets. An app that can't open its second screen beside the first feels
  like a phone app stretched.
- **Floating views** are what timers, calls, rides, deliveries and video
  apps are expected to have. Today they need each platform's API written
  in Swift, Kotlin and JavaScript separately, which is what Elysium is for
  avoiding.

## What it costs

- **New syntax:** none. There's one new view, `<Float>`, and calls on
  `screen`.
- **Builds:** when a program uses them, the build adds the platform
  settings:
  - iPad scenes;
  - an Android activity's `supportsPictureInPicture`;
  - an iOS widget extension target for Live Activities, written by the
    `--target swiftui`/`xcode` build from the `<Float>`'s views.
- **Size:** nothing in programs that don't use them.

## Other ways

- **One `window` module with platform-specific options:** simpler to
  describe, but every program would branch by platform. `<Float>` says what
  the app wants, and each target does its best version, as `<Sheet>` and
  `<Picker>` do.
- **Video picture-in-picture only:** covers players, not timers and
  deliveries. Document Picture-in-Picture and Android's picture-in-picture
  take any views, so the general form is possible on most targets.

## Open questions

- On iPhones, whether a Live Activity's values should be sent by a server
  through push (ActivityKit push tokens) as well as by the app. It's needed
  for deliveries tracked while the app isn't running.
- Several `<Float>`s at once: the platforms allow one picture-in-picture
  window per app, so the first open one floats and the others wait. That
  should be confirmed against real use.
