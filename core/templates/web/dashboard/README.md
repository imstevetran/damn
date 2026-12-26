# {Title}

A dashboard of a shop's sales, made with Elysium from the `web/dashboard`
template: figure cards (revenue, orders, average order, the change from last
week), a chart of revenue day by day, revenue by region as bars, and the
latest orders, all filtered by region with a Picker. It fits a phone, a
tablet and a desktop, and has a dark mode.

## Run it

    elysium dev src/app.elyx                                  # serves it, reloading on save
    elysium build --target web --release src/app.elyx -o build/site   # the page to ship
    elysium test src/app.elyx                                 # the specs

## Make it yours

- **Your data**: `orders` at the top is plain records (day, region, customer, cents). Load yours instead with `http.get(...)` and `json.parse`, or from a database on a server (`sql.open(...)`). Money is kept in whole cents, so sums are exact.
- **The figures** come from `figures(region)`: add one there (refunds, new customers) and a `<Figure>` for it in `App`.
- **The chart** is an `Svg` path from `linePath(values, width, height)`; give it other values (orders per day, visitors) the same way.
- **The look** is the `theme` blocks (and `theme dark`): colours, `font`, `radius`. `success` and `danger` colour the change from last week.
- **The layout** follows the screen: `columns()` puts two figure cards in a row on a phone and four on wider screens.

Keep the specs at the bottom passing when you change the sums.
