// tests/screens/await_redraw.elyx in the browser: what an async function
// changes after an await is drawn, with no event or timer after it.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  let text = "";
  for (let i = 0; i < 40; i++) {
    await wait(50);
    text = [...document.querySelectorAll("p")].map((p) => p.textContent).join(" | ");
    if (text !== "waiting") break;
  }
  t.eq(text, "loaded", "the var set after the await is drawn");
};
