# RFC: React components in web apps

- Start date: 2026-12-28
- Status: accepted (2026-12-28); steps 1 to 3 built (2026-12-29). Asked for by the maintainer: "if a user wants to use React as a component library, we shouldn't prevent them".

## What it adds or changes

A web app can show React components from npm, as they are (not ported), as
views among its own. `import "npm:react-day-picker" as days` names the
package, and its components are tags: `<days.DayPicker ...>`. Its props are
Elysium values, its callbacks are Elysium functions, and the component
redraws when they change. Elysium's own views can go inside it.

```elysium
import "npm:react-day-picker" as days
import "npm:react-day-picker/style.css"

component Booking {
    state picked: String? = nil

    render {
        <Column spacing={12}>
            <Text>{"Picked: " + (picked ?? "nothing yet")}</Text>
            <days.DayPicker mode="single" onSelect={(d) -> { picked = js.str(d) }} />
        </Column>
    }
}
```

It shows the calendar, and "Picked: Mon Dec 28 2026 ..." (the JavaScript date, as text) once a day is clicked.

## Why

- Teams have React component libraries already: their design system, or
  MUI, Radix, shadcn/ui, Mantine, a charting or map library. Rewriting
  them before trying Elysium is a reason not to try it.
- Some React libraries have no counterpart yet (rich text editors, data
  grids, maps). `elysium add` ports packages to Elysium, but a library
  built on React's own runtime can't be ported that way: it needs React.
- Elysium should be the language the app is written in, not the only code
  it may touch. A web app that uses a React date picker is still an
  Elysium app.

## How it works on each target

**The web** (`--target web`, `elysium dev`):

- `import "npm:<package>" as name` (and `"npm:<package>/<path>"`) is an npm
  dependency used as it is. The build puts each one in the project's
  `package.json` (created if missing), installs with npm into
  `node_modules`, and bundles what the page imports with esbuild, with
  React and ReactDOM once. `import "npm:<package>/x.css"` puts the
  package's style sheet in the page.
- A tag `<name.Component prop={...}>` makes a host element in the page
  and renders the component into it with `createRoot`. Each Elysium draw
  renders it again with the new props (React keeps its own state between
  them), and it's unmounted when the view goes away.
- **Props** go across as JavaScript values: text, numbers, Bools, lists,
  records and nil (`null`). A function becomes a callback. When React calls
  it, the Elysium function runs and the app draws again, as any event does.
  A value from React (an event, a `Date`) arrives as `Any`, read with the
  `js` module (`js.get`, `js.str`).
- **Children:** text and other components of the same import go to React
  as they are. Elysium views inside a component are drawn by Elysium into
  an element that React holds as a child, so a React dialog can hold an
  Elysium form.
- **Types:** props are `Any`. When the package has TypeScript declarations
  (`.d.ts`), a later step can check prop names and kinds from them.
- **Release builds** minify the bundle with esbuild; tree shaking keeps
  only what's imported.

**Other targets** (native, Flutter, SwiftUI, Compose, the ESP32, games):
React needs a browser's DOM, so an `npm:` import is a build error there
that says so: "`react-day-picker` is a React package: it runs on the web
(`--target web`); for the other targets, show an Elysium view with
`expect`/`actual`". `elysium compat` lists the program as web-only and
names the import. A program meant for several targets keeps the React part
behind `expect` / `actual(js)`, as other platform code is.

**Specs** run on Node without a page: a React tag there draws nothing,
and the rest of the component works as usual.

## What it costs

- **New syntax:** none beyond an import path that starts with `npm:` and a
  tag with a module name in front (`<days.DayPicker>`).
- **Tools:** a web build of a program with `npm:` imports needs Node and
  npm (as `--target js` does), and fetches the packages and esbuild the
  first time. A program without them builds as today, with nothing added.
- **Size:** React and ReactDOM are about 45 KB gzipped, plus the
  components used. Pages without React imports are unchanged.
- **Licenses:** packages are used as published, not ported, so their
  licenses come with them; the build lists them in `licenses.txt` beside
  the page.

## Other ways

- **Port React itself to Elysium** (`elysium add react`): React's runtime
  is large and tied to JavaScript's event loop and the DOM, and every
  library built on it would have to be ported too. A ported React would
  also lag behind the real one.
- **Only `expect` / `actual(js)` with hand-written JavaScript:** possible
  today, but it means writing mounting code in JavaScript for every
  component, which is what Elysium is for avoiding.
- **Web Components only** (custom elements): fine for libraries that ship
  them, but most React libraries don't, and wrapping each by hand is the
  same work as above. A later RFC can add `<web.my-element>` the same way.

## Decisions (settled on acceptance)

- **`elysium add` and React packages:** a package that depends on React
  (`react` or `react-dom` among its peer dependencies or dependencies) is
  added as an `npm:` dependency, not ported. The output says it's
  web-only and shows the import (`import "npm:react-day-picker" as
  days`).
- **The page's first draw:** React components are left out of index.html
  at first: their host element is there, empty, at its place in the
  layout. Drawing them ahead with `renderToString` is a later step.
- **React's version:** React 19, pinned by the build. A project that
  lists `react` in its own `package.json` uses that version instead.

## Order of work

1. `npm:` imports in web builds: package.json, npm install and an
   esbuild bundle, style sheets, and the error on other targets.
2. React tags: mounting, props and callbacks, redrawing, unmounting.
3. Elysium views as children of a React component.
4. `elysium add` for React packages, `elysium compat`, and the docs
   (UI.md, ai.md).
