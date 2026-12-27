// tests/screens/svg_stretch.elyx in the browser: a stretched Svg is as wide
// as its 300-wide Column and keeps its viewBox's 3:1 shape; one without
// stretch keeps its viewBox's own size.
export default async (t) => {
  await new Promise((r) => setTimeout(r, 50));
  const [wide, small] = document.querySelectorAll("svg");
  const a = wide.getBoundingClientRect(), b = small.getBoundingClientRect();
  t.eq(Math.round(a.width), 300, "as wide as its parent");
  t.eq(Math.round(a.height), 100, "as tall as its shape makes it");
  t.eq(Math.round(b.width), 20, "one without stretch keeps its size");
};
