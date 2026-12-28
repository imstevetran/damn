// tests/screens/game_queries.ely on the web canvas: queries between 3D
// shapes don't draw the 3D so far, so the far box stays behind the near one.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(600);
  const c = [...document.querySelectorAll("canvas")].sort((a, b) => b.width - a.width)[0];
  const ctx = c.getContext("2d");
  const k = c.width / 640;
  const px = (x, y) => [...ctx.getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data].slice(0, 3);
  const [r, g, b] = px(320, 200);
  t.eq(r > 120 && b < 90, true, "the near box is in front: " + [r, g, b]);
  let blue = false;
  for (let x = 0; x < 640; x += 4) { const [rr, , bb] = px(x, 200); if (bb > 120 && rr < 90) blue = true; }
  t.eq(blue, true, "and the far box is drawn around it");
};
