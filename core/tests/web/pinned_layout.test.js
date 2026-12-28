// tests/screens/pinned_layout.elyx in the browser: a pinned Column's
// onLayout reports its real height after each switch, not 0.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(200);
  const shown = () => document.querySelector("p").textContent;
  const height = () => Number(shown().split(" ")[1]);
  const first = height();
  t.eq(first > 10, true, "its height at first: " + shown());
  document.querySelector("button.ely-button").click();
  await wait(200);
  const second = height();
  t.eq(second > first, true, "taller with two lines: " + shown());
  document.querySelector("button.ely-button").click();
  await wait(200);
  t.eq(height(), first, "back to one line: " + shown());
};
