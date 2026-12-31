// examples/game3d/lines.dn on the web canvas: a cube's edges, a line hidden
// where the cube is in front of it, and a dashed one on the ground, where
// the native runtime draws them.
export default async (t) => {
  await new Promise((r) => setTimeout(r, 600));
  const c = [...document.querySelectorAll("canvas")].sort((a, b) => b.width - a.width)[0];
  const ctx = c.getContext("2d"), k = c.width / 480;
  const px = (x, y) => [...ctx.getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data].slice(0, 3);
  t.eq(px(240, 117), [255, 190, 11], "the cube's top edge, in its own colour");
  t.eq(px(100, 122), [255, 0, 0], "the line behind the cube, beside it");
  t.eq(px(240, 122)[2] > 120, true, "the cube hides it: " + px(240, 122));
  t.eq(px(145, 256), [22, 163, 74], "a dash");
  t.eq(px(173, 256)[0] > 150, true, "the ground between two dashes: " + px(173, 256));
};
