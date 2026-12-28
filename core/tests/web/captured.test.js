// tests/screens/captured.elyx in the browser: screen.capture gives a PNG of
// the page, with the red square pinned at its top left.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  t.eq(t.texts(), ["Captured: not yet"], "at start");
  t.click("Capture");
  let text = "";
  for (let i = 0; i < 300; i++) {
    await wait(100);
    text = t.texts()[0];
    if (text !== "Captured: not yet") break;
  }
  t.eq(text, "Captured: #ff0000ff true", "the capture's top left is the red square");
};
