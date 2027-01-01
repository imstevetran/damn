// A game's dialog (game.ui): centred by justify and align, its padding by
// side, with a soft shadow written as text.
export default async (t) => {
  const cv = document.querySelector("canvas"), c = cv.getContext("2d");
  const k = cv.width / 400;
  const at = (x, y) => [...c.getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data].slice(0, 3);
  // (Once it's drawn: a busy computer takes its time.)
  for (let i = 0; i < 100 && at(110, 150)[0] === 0; i++) await new Promise((r) => setTimeout(r, 50));
  t.eq(at(110, 150), [255, 255, 255], "the dialog, 100 from the left");
  t.eq(at(20, 20), [255, 209, 102], "the game away from it");
  // Under it the shadow fades out as it goes down.
  const reds = [203, 211, 219].map((y) => at(200, y)[0]);
  t.eq(reds[0] < reds[1] && reds[1] < reds[2] && reds[2] < 255, true, "the shadow under it: " + reds);
  t.eq(at(200, 230)[0], 255, "past the shadow");
};
