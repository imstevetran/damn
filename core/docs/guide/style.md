---
title: Style
description: theme blocks and roles, dark mode, fonts, borders, shadows, gradients, hover, animation, style sheets
modules:
---

# Style

A `theme` block at the top of a file styles the whole app. `theme dark { ... }`
sets the colours for dark mode. A colour can then name a role
(`background="surface"`), `"surface/50"` is a role at 50% opacity, and
`<Button variant="danger">` picks one of the theme's buttons.

```elysium
theme {
    primary: "#1f3a5f",
    background: "#f6f1e7",
    text: "#1c1917",
    font: "Georgia",
    radius: 6
}

theme dark {
    primary: "#9cc2f0",
    background: "#16181d",
    text: "#ecebe8"
}

component App {
    render {
        <Column padding={24} spacing={12} background="gradient(135, #1f3a5f, #3d6a9e)">
            <Text size={28} weight={700} font="heading" color="white">"Plans"</Text>
            <Card padding={16} radius={12} border="1 #e4e4e7" shadow={2} hoverBackground="surface" animate={true} transition="fade" onClick={print("open")}>
                <Text lineHeight={1.4}>"A card that is a button"</Text>
            </Card>
            <Button label="Delete" variant="danger" onClick={print("gone")} />
        </Column>
    }
}
```

- A `Text` takes `size`, `weight`, `font` (`"heading"`, `"body"`, a family name or a font file), `letterSpacing`, `lineHeight`, `align`, `tabular` and `heading={1}`.
- Any view takes:
  - `radius` and `border="1 #e4e4e7"`;
  - `shadow={2}` (0 to 4), or `shadow="0 8 24 #1c191722"` (across, down, blur, colour);
  - `background`: a colour, a role, `gradient(...)` or `dots(...)`;
  - `opacity`, `hoverBackground`, `hoverColor` and `pressedBackground`;
  - `cursor="grab"`.
- `transition="fade"` (or `"slide"`, `"scale"`) animates a view in when it appears. `animate={true}` makes its changes of size, padding and colour glide.
- `<Svg path="M4 12 12 4 20 12" stroke="primary" strokeWidth={2} viewBox="0 0 24 24" width={24} />` draws icons. `paths={[...]}` draws several paths, each with its own stroke, fill and dash.
- `import "styles.scss"` (or `.css`, `.sass`, `.less`) turns its classes into props for `class="card"`, its `:root` variables into theme roles, and its dark `@media` into `theme dark`.
- An icon-only button needs `description="Close"`: the text a screen reader says.
