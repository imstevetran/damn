// tests/screens/pinch.dnx: a <Game> inside an app sees two fingers, pinches
// with them, and its mouse follows the first one only.
const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(r))));
export default async (t) => {
  await frames();
  const canvas = document.querySelector("canvas.ely-game"), ctx = canvas.getContext("2d");
  const finger = async (type, id, x, y) => {
    const r = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new PointerEvent(type, { pointerId: id, pointerType: "touch", clientX: r.left + x, clientY: r.top + y, bubbles: true }));
    await frames();
  };
  const at = (x, y) => { const k = canvas.width / 300; return [...ctx.getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data].slice(0, 3).join(); };
  const white = "255,255,255", red = "255,0,0", blue = "0,0,255", green = "0,255,0";
  await finger("pointerdown", 7, 50, 200);
  t.eq(t.texts()[0], "Fingers seen: 1", "one finger");
  await finger("pointerdown", 8, 150, 200);
  t.eq(t.texts()[0], "Fingers seen: 2", "two fingers");
  t.eq([at(95, 10), at(110, 10)], [red, white], "not pinched yet");
  await finger("pointermove", 8, 250, 200);
  t.eq([at(190, 10), at(210, 10)], [red, white], "twice as far apart: twice as big");
  t.eq([at(45, 50), at(60, 50)], [blue, white], "the mouse stays with the first finger");
  await finger("pointerup", 8, 250, 200);
  t.eq(at(45, 50), blue, "the second lifts: still held");
  await finger("pointerup", 7, 50, 200);
  t.eq(at(45, 50), green, "the first lifts: let go");
  await finger("pointerdown", 9, 20, 200);
  t.eq(at(15, 50), blue, "and a new one holds again");
  await finger("pointercancel", 9, 20, 200);
  t.eq(at(15, 50), green, "one the browser takes away lets go");
};
