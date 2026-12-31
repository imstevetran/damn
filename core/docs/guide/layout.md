---
title: Layout
description: Row, Column, Grid, Stack, Sheet, padding, sizes and fitting the screen
modules: screen.size, screen.width, screen.height, screen.orientation, screen.safeArea, screen.keyboardHeight, screen.installed, screen.fold, screen.hidden, screen.onShow, screen.simulateFold
---

# Layout

- `<Row>` and `<Column>` place their children, with `spacing`, `justify` and `align`.
  - `justify` is `"start"`, `"center"`, `"end"`, `"between"`, `"around"` or `"evenly"`.
  - `align` is `"start"`, `"center"`, `"end"` or `"stretch"`.
- A child with `grow={1}` takes the room that's left over.
- `<Row wrap={true}>` wraps onto more lines, and `<Grid columns={3}>` makes equal columns.
- Any view takes `padding="12 20"` (by side, as in CSS) and `minWidth`, `maxWidth`, `minHeight`, `maxHeight`.
- In a `<Stack>`, a child with `top`, `left`, `right` or `bottom` is pinned over the others.
- A layout reads `screen.size()`: `"phone"` under 600 points wide, `"tablet"` under 1024, else `"desktop"`. The view draws again, keeping its state, when the window resizes or the phone turns.
- A foldable's shape is `screen.fold()` (`{state, angle, panels, hinges}`); a spec tries one with `screen.simulateFold("half")`, and `screen.simulateFold(nil)` ends it.
- On a phone, a side panel becomes a `<Sheet>`, put last in a `Stack`: a bottom sheet that a tap or a drag on its handle opens.

```elysium
component App {
    state open = false

    render {
        <Stack>
            <Column padding="16 20" spacing={12}>
                <Row justify="between" align="center">
                    <Text heading={1}>"Rooms"</Text>
                    <Button label="Filters" onClick={open = true} />
                </Row>
                <Grid columns={if screen.size() == "phone" { 1 } else { 3 }} spacing={12}>
                    <Card padding={12}><Text>"Kitchen"</Text></Card>
                    <Card padding={12}><Text>"Den"</Text></Card>
                    <Card padding={12}><Text>"Hall"</Text></Card>
                </Grid>
                <Row>
                    <Text grow={1}>"Total"</Text>
                    <Text tabular={true}>"3"</Text>
                </Row>
            </Column>
            <Sheet peek={120} open={open} onChange={(o) -> { open = o }}>
                <Text>"Filters go here"</Text>
            </Sheet>
        </Stack>
    }
}
```
