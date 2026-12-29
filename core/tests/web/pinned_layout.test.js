// tests/screens/pinned_layout.elyx in the browser: a pinned Column's
// onLayout reports its real height after each switch, not 0.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// Waits until `ok()` holds, up to 5 seconds: a busy computer (the test
// suite runs several programs at once) can take longer than a frame or two.
const until = async (ok) => {
  for (let i = 0; i < 100 && !ok(); i++) await wait(50);
};
export default async (t) => {
  const shown = () => document.querySelector("p")?.textContent ?? "";
  const height = () => Number(shown().split(" ")[1]);
  await until(() => height() > 10);
  const first = height();
  t.eq(first > 10, true, "its height at first: " + shown());
  document.querySelector("button.ely-button").click();
  await until(() => height() > first);
  const second = height();
  t.eq(second > first, true, "taller with two lines: " + shown());
  document.querySelector("button.ely-button").click();
  await until(() => height() === first);
  t.eq(height(), first, "back to one line: " + shown());
};
