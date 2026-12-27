// tests/screens/game_view_gpu.elyx in Chrome: the view draws whether or not
// WebGPU is there, and game.gpu() agrees with the canvas that shows.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  for (let i = 0; i < 100 && t.texts()[0] === "drawn with not yet"; i++) await wait(50);
  // Long enough for the renderer to load, or to give up.
  await wait(2500);
  const said = t.texts()[0];
  const over = [...document.querySelectorAll("canvas")].filter((c) => !c.classList.contains("ely-game") && c.style.visibility !== "hidden");
  t.eq(said === "drawn with WebGPU" || said === "drawn with 2D canvas", true, "the frame runs (" + said + ")");
  t.eq(said === "drawn with WebGPU", over.length === 1, "game.gpu() is true just when the WebGPU canvas shows");
  // The overlay stays the row's last child through redraws.
  const row = document.querySelector(".ely-game").parentElement;
  t.eq(row.querySelectorAll(":scope > .ely-text").length, 1, "the row's own views are still there");
};
