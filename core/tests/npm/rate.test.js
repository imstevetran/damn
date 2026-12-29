// tests/npm/rate.elyx in the browser: React components from an npm package
// as tags (RFC 0005).
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, ok) => {
  for (let i = 0; i < 100 && !ok(); i++) await wait(20);
  if (!ok()) throw new Error("waited for " + what);
};
const button = (label) => [...document.querySelectorAll("button")].find((b) => b.textContent === label);

export default async (t) => {
  await until("the stars", () => button("Star 2"));
  // Each React tag draws on its own: wait for the badge and the views inside.
  await until("the badge", () => document.querySelector(".stars-badge"));
  await until("the views inside", () => document.querySelector(".stars-inside .ely-text"));
  t.eq([...document.querySelectorAll(".stars > button")].map((b) => b.textContent), ["Star 1", "Star 2", "Opened 0"], "count={rated + 2}: two stars, and React's own button");
  t.eq(document.querySelector(".stars-label").textContent, "Rate it", "a text prop");
  const border = () => getComputedStyle(document.querySelector(".stars")).borderTopColor;
  await until("the style sheet", () => border() === "rgb(255, 0, 0)").catch(() => {});
  t.eq(border(), "rgb(255, 0, 0)", "the package's style sheet is in the page");
  t.eq(document.querySelector(".stars-badge").textContent, "Badge 0", "a component inside an object: <stars.Parts.Badge>");
  t.eq(document.querySelector(".stars-inside .ely-text").textContent, "Inside: 0", "Elysium's own views inside a React component");
  // React's own state, then a callback that changes the app's.
  button("Opened 0").click();
  await until("React's state", () => button("Opened 1"));
  button("Star 2").click();
  await until("the app to draw again", () => t.texts()[0] === "Rated: 2");
  await until("new props", () => button("Star 4"));
  t.eq(button("Opened 1") != null, true, "a redraw keeps React's state");
  t.eq(document.querySelector(".stars-inside .ely-text").textContent, "Inside: 2", "the views inside it draw again");
  t.eq(document.querySelector(".stars-badge").textContent, "Badge 2", "and every React tag's props");
  // Gone from the page: React's tree goes too.
  t.click("Hide");
  await until("the stars to go", () => !document.querySelector(".stars"));
  t.eq(document.querySelectorAll(".ely-react").length, 1, "only the badge's element is left");
};
