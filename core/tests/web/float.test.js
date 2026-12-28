// tests/screens/float.elyx in the browser: <Float> moves its views to a
// Document Picture-in-Picture window (stood in for here, as browsers open
// one only for a real click), they keep drawing there, and closing it runs
// onClose. Without Document Picture-in-Picture, onUnavailable runs.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(50);
  const note = () => document.querySelector("p").textContent;
  const [float, later] = document.querySelectorAll("button.ely-button");
  const doc = document.implementation.createHTMLDocument("floating");
  const on = {};
  let asked = null;
  const win = { document: doc, closed: false, close() { this.closed = true; }, addEventListener(n, f) { on[n] = f; } };
  Object.defineProperty(window, "documentPictureInPicture", { configurable: true, value: { requestWindow: async (o) => { asked = o; return win; } } });
  float.click();
  await wait(100);
  t.eq(JSON.stringify(asked), '{"width":220,"height":120}', "a window of the Float's size");
  t.eq(doc.body.textContent, "12 min", "its views are in the floating window");
  t.eq(document.querySelector(".ely-float").textContent, "", "and not in the page");
  later.click();
  await wait(100);
  t.eq(doc.body.textContent, "13 min", "they draw again there when the state changes");
  on.pagehide();
  await wait(100);
  t.eq(note(), "closed", "closing the window runs onClose");
  t.eq(document.querySelector(".ely-float").textContent, "13 min", "and the views come back to the page");
  Object.defineProperty(window, "documentPictureInPicture", { configurable: true, value: undefined });
  float.click();
  await wait(100);
  t.eq(note(), "can't float here", "without it, onUnavailable runs");
};
