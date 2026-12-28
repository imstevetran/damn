// A React component, as a library on npm ships one: Elysium's test of
// React tags (props, callbacks, React's own state, Elysium views inside).
import * as React from "react";

export function Stars({ count = 3, label = "", onRate, children }) {
  // React's own state, which a redraw by Elysium keeps.
  const [opened, setOpened] = React.useState(0);
  const h = React.createElement;
  return h("div", { className: "stars" },
    h("span", { className: "stars-label" }, label),
    ...Array.from({ length: count }, (_, i) => h("button", { key: i, onClick: () => onRate && onRate(i + 1) }, "Star " + (i + 1))),
    h("button", { onClick: () => setOpened(opened + 1) }, "Opened " + opened),
    h("div", { className: "stars-inside" }, children));
}

export const Parts = { Badge: ({ text }) => React.createElement("b", { className: "stars-badge" }, text) };
