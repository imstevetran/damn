# shadcn/ui for Elysium

[shadcn/ui](https://github.com/shadcn-ui/ui)'s components, written again in
Elysium (`.elyx`): its default theme and its buttons, form controls, cards,
tabs, accordions, dialogs, sheets, menus, toasts, alerts and tables. The
look (colours, radius, sizes, type) and the behaviour (focus ring, keyboard,
open and close) are carried over from shadcn's source; no React, Radix or
Tailwind code is included. MIT, as shadcn/ui is: see `LICENSE` and `NOTICE`.

It uses only views every UI target has (`Button`, `Text`, `Row`, `Column`,
`Stack`, `Svg`, `TextField`, `Slider`, `Image`, `ScrollView`), so the same
code builds for the web, Flutter, SwiftUI and Compose. It has been looked at
on the web and on Flutter; see "Gaps" for where the two still differ.

```elysium no-run
import "#/shadcn"

component App {
    state agree = false

    render {
        <Column spacing={12} padding={24}>
            <UiCheckbox checked={agree} onChange={(c) -> { agree = c }} label="Accept terms and conditions" />
            <UiButton label="Continue" disabled={!agree} onClick={() -> { print("go") }} />
        </Column>
    }
}
```

`example/gallery.elyx` shows every component:

```sh
elysium build --target web example/gallery.elyx -o site/
elysium build --target flutter example/gallery.elyx -o app/
elysium test src/logic.ely          # the components' logic (also --target dart, native)
```

## The theme

Importing the package brings shadcn's default "neutral" theme, light and
dark, as theme roles (`src/theme.elyx`): `background`, `text` (shadcn's
`foreground`), `card`, `popover`, `primary`/`onPrimary`, `secondary`,
`muted`/`mutedForeground`, `accent`, `destructive`, `border`, `input`,
`ring`, a 10-point `radius` and a 3-wide `focus` ring. Any view can name
them (`color="mutedForeground"`, `background="muted/50"`). To change the
palette, add a `theme { ... }` of your own with the roles to change.

## Components

Each is named after shadcn's with `Ui` in front, so none hides one of
Elysium's own views.

| Component | What it takes |
| --- | --- |
| `UiButton` | `label`, `variant` (default, secondary, outline, ghost, destructive, link), `size` (xs, sm, default, lg, icon, icon-xs, icon-sm, icon-lg), `icon`, `iconRight`, `disabled`, `block`, `description`, `onClick`, or views of its own |
| `UiLabel` | `text`, `muted` |
| `UiInput` | `value`, `onChange`, `placeholder`, `type` (text, email, password, number, tel, url), `autocomplete`, `maxLength` |
| `UiTextarea` | `value`, `onChange`, `placeholder` |
| `UiCheckbox` | `checked`, `onChange`, `label`, `disabled` |
| `UiSwitch` | `on`, `onChange`, `label`, `size` (default, sm), `disabled` |
| `UiRadioGroup` | `options`, `value`, `onChange` |
| `UiSelect` | `options`, `value`, `onChange`, `placeholder`, `width` |
| `UiSlider` | `value`, `onChange`, `min`, `max`, `width` |
| `UiCard` | views: `UiCardHeader` (`title`, `description`, an action as its views), `UiCardContent`, `UiCardFooter` (`stacked`, `justify`) |
| `UiBadge` | `label`, `variant`, `icon` |
| `UiSeparator` | `vertical`, `length` |
| `UiAvatar` | `src`, `name` (its initials are the fallback), `fallback`, `size` (sm, default, lg) |
| `UiSkeleton` | `width`, `height`, `radius` |
| `UiProgress` | `value` (0 to 100) |
| `UiTabs` | `tabs`, `value`, `onChange` (show the content with `if value == ...`) |
| `UiAccordion` | `UiAccordionItem`s: `title`, `open`, `onToggle`, `last`; `accordionToggle(open, item, multiple)` keeps the open list |
| `UiDialog` | `title`, `description`, `onClose`, `most` (its widest), views; `UiDialogFooter` for its buttons |
| `UiSheet` | `title`, `description`, `side` (right, left, top, bottom), `onClose`, views |
| `UiPopover` | `label`, `variant`, `width`, views |
| `UiTooltip` | `text`, views (what it's about) |
| `UiDropdownMenu` | `label`, `items` (made with `menuItem`, `menuDanger`, `menuDisabled`, `menuLabel`, `menuSeparator`), `onSelect`, `width` |
| `UiToaster` | `toasts`, `onDismiss`, `duration`; `toastPush(toasts, title, description, kind)` and `toastDrop(toasts, id)` |
| `UiAlert` | `title`, `description`, `variant` (default, destructive), `icon` |
| `UiTable` | `columns`, `rows`, `footer`, `caption`, `align` (per column: start, center, end) |

The icons shadcn uses are in `src/icons.ely` (`iconCheck`, `iconPlus`,
`iconChevronDown`, `iconX`, `iconInfo`, ...), as path data for `icon=` or an
`<Svg>`.

### Dialogs, sheets and toasts

They cover the app, so the app's outermost view is a `Stack` that fills the
window, with the page scrolling under them:

```elysium no-run
<Stack grow={1}>
    <ScrollView top={0} left={0} right={0} bottom={0}>
        ...the app...
    </ScrollView>
    <UiToaster bottom={24} right={24} toasts={toasts} onDismiss={(id) -> { toasts = toastDrop(toasts, id) }} />
    if editing {
        <UiDialog top={0} left={0} right={0} bottom={0} title="Edit profile" onClose={() -> { editing = false }}>
            ...
        </UiDialog>
    }
</Stack>
```

A Dialog or Sheet closes from its cross or a click on the dimmed page.

## Behaviour

- Every control is a platform button underneath: Tab reaches it, Enter or
  Space presses it, the focus ring shows on keyboard focus only, and a
  screen reader calls it a button. Checkbox, Switch, Radio, Tabs and Select
  options say whether they're on (`pressed`); Select, Popover, Dropdown,
  Tooltip and Accordion items say whether they're open (`expanded`), and an
  Accordion item's heading is a heading.
- A click on a Checkbox's, Switch's or Radio's label flips it, as a
  `<label>` does.
- Hover and press colours are shadcn's (`hover:bg-primary/90`,
  `hover:bg-accent`...); the Switch's thumb glides; the Skeleton pulses;
  popovers, menus and dialogs come in with shadcn's fade and zoom.

## Gaps

What Elysium can't do yet that these components need. Each component does
the closest honest thing meanwhile.

1. **A Button's padding on Flutter.** On Flutter `padding` goes around the
   Material button rather than inside it, and the button keeps its own
   24-point sides and 64 by 40 least size; on the web it's inside. So
   Flutter's buttons are 48 points wider than shadcn's, and a square icon
   button can't be had there (its icon is squeezed out). A `Card` on Flutter
   likewise keeps 12 of padding inside and a 4-point margin. A disabled
   Button on Flutter takes Material's grey instead of its own colour at
   half opacity. Here the buttons give their height, put their padding in
   a Row inside, and the icon sizes are not fixed in width.
   ```elysium no-run
   <Button onClick={print("add")} width={36} height={36} padding={0}>
       <Svg path="M5 12h14M12 5v14" stroke="#ffffff" strokeWidth={2} viewBox="0 0 24 24" width={16} />
   </Button>
   ```
2. **A TextField's look.** Flutter always draws Material's outline (4-point
   corners, its own colours, 56 tall); `border`, `radius`, `height` and
   `padding` go around it, giving two borders. There's no `enabled`, no
   invalid state, and no field of several lines, so `UiInput` is the
   platform's field at shadcn's type size and `UiTextarea` is one line.
   ```elysium no-run
   <TextField value=name height={36} radius={8} border="1 #e5e5e5" padding="4 12" />
   ```
3. **A view that floats at another view's place.** Popover, Dropdown menu,
   Select and Tooltip open under their trigger in the page's flow, moving
   what's below, instead of floating over it. A Stack's pinned child outside
   the Stack is cut off (and can't be clicked) on Flutter, and `onLayout`
   gives a size but not a place. Needed: a popover view anchored to another
   (`<Popover anchor=...>`), or `onLayout` with the view's place in the
   window plus a Stack that doesn't clip.
   ```elysium no-run
   <Stack>
       <Button label="Menu" onClick={open = !open} />
       <Column top={40} left={0} background="#ffffff"><Text>"Profile"</Text></Column>
   </Stack>
   ```
4. **Keys.** No view takes a key handler, so Esc doesn't close a Dialog,
   Sheet, Popover or menu, arrow keys don't move through Tabs, a Radio
   group, a Select or a menu, and there's no type-ahead. A Dialog doesn't
   keep the focus inside it or give it back when it closes. Needed: `onKey`
   on views and a focus scope.
5. **Hover.** No view says when the mouse is over it, so a Tooltip opens on
   a press instead of on hover or focus, and the link variant and Accordion
   titles don't underline under the mouse. Needed: `onHover` (or a
   `hoverUnderline`).
6. **Roles for screen readers.** Only button, toggle (`pressed`), `expanded`
   and headings can be said: Checkbox, Switch and Radio are heard as toggle
   buttons, Tabs as buttons, and a toast isn't a live region (`status`), so
   it isn't read out when it appears. Needed: a `role` prop.
7. **A see-through colour in a theme.** `theme dark { border: "#ffffff/10" }`
   is written into the page's CSS as `--ely-border: #ffffff/10;`, which the
   browser drops. The theme here writes `#ffffff1a` instead.
8. **`key` on a growing child, on Flutter.** A child with both `key` and
   `grow` doesn't grow on Flutter (the web shares the room). The Table's
   cells have no keys for this.
   ```elysium no-run
   <Row width={300}>
       for i in [0, 1] {
           <Row key={i} grow={1} background="#eeeeee"><Text>"cell"</Text></Row>
       }
   </Row>
   ```
9. **`justify` inside a wrapping Row, on Flutter.** A Row given any
   `justify` (even `"start"`) takes the whole width on Flutter when it's in
   a `Row wrap={true}`, so a Button holding it fills the line; on the web it
   keeps its own width. `UiButton` gives `justify` only when it's `block`.
   ```elysium no-run
   <Row wrap={true}>
       <Button onClick={print("a")}><Row justify="start"><Text>"A"</Text></Row></Button>
   </Row>
   ```
10. **A shadow under a see-through view, on Flutter.** Flutter draws a box's
    shadow under its fill, so a clear box with a shadow shows a grey disc;
    CSS doesn't draw it there. Fields are filled with the page's white in
    light mode for this.
11. **A view leaving.** There's no `onDisappear`, so the Skeleton's pulse
    timer keeps running after the Skeleton is gone (and a Flutter widget test
    of a page with one fails on a pending timer). Views leave without an
    animation, a side Sheet slides up rather than in from its side, a
    chevron can't turn (the Accordion swaps it), and an Accordion's content
    doesn't grow open.
12. **An Image that fails.** `Image` doesn't say when its picture can't
    load, so an Avatar shows its initials only when it has no `src`.
13. **Slider and Select's own look.** The Slider is the platform's slider:
    its track and thumb can't take shadcn's colours and sizes.
14. **Components under a name.** `import "./ui.elyx" as ui` then
    `<ui.Button />` is a parse error ("Expected tag or attribute name in
    XML"), so the components carry a `Ui` prefix instead.
