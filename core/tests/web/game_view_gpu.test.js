// tests/screens/game_view_gpu.elyx in Chrome: the view draws whether or not
// WebGPU is there, game.gpu() agrees with the canvas that shows, and a
// button laid over the view stays on top.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  for (let i = 0; i < 100 && t.texts()[0] === "drawn with not yet"; i++) await wait(50);
  // Long enough for the renderer to load, or to give up.
  await wait(2500);
  const said = t.texts()[0];
  const shown = [...document.querySelectorAll("canvas")].filter((c) => getComputedStyle(c).display !== "none");
  t.eq(said === "drawn with WebGPU" || said === "drawn with 2D canvas", true, "the frame runs (" + said + ")");
  t.eq(shown.length, 1, "one canvas shows");
  t.eq(said === "drawn with WebGPU", shown[0].$elyOver === true, "game.gpu() is true just when the WebGPU canvas shows");
  // The button over the view is what a click there reaches.
  const b = t.button("Over"), r = b.getBoundingClientRect();
  t.eq(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === b, true, "the button is on top of the view");
  b.click();
  await wait(50);
  t.eq(t.texts()[1], "pressed 1", "and takes the click");
};
