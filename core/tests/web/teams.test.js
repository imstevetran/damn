// examples/sprites/teams.dnx: how an Image fits its box, a sprite multiplied
// by a colour, and a sound from a button's click.
let sources = 0;
const Real = globalThis.AudioContext;
globalThis.AudioContext = class extends Real {
  createBufferSource() { sources++; return super.createBufferSource(); }
};
export default async (t) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  t.eq([...document.querySelectorAll("img")].map((i) => getComputedStyle(i).objectFit).join(" "), "contain cover fill", "each way to fit");
  const canvas = document.querySelector("canvas");
  let sums;
  for (let i = 0; i < 40; i++) {
    await wait(50);
    // Each sprite's brightest red, green and blue, leaving out the background.
    const k = canvas.width / 448, ctx = canvas.getContext("2d");
    sums = [0, 64, 128].map((x) => {
      const d = ctx.getImageData(x * k, 0, 64 * k, 64 * k).data, most = [0, 0, 0];
      for (let p = 0; p < d.length; p += 4) {
        if (d[p] === 0x1d && d[p + 1] === 0x1b && d[p + 2] === 0x26) continue;
        for (let c = 0; c < 3; c++) most[c] = Math.max(most[c], d[p + c]);
      }
      return most;
    });
    if (sums[0][0] > 0) break;
  }
  t.eq(sums[0][0] > 60 && sums[0][1] > 60, true, "the sheet's own colours: " + sums[0]);
  t.eq([sums[1][0] === sums[0][0], sums[1][1], sums[1][2]], [true, 0, 0], "times red, only red is left: " + sums[1]);
  t.eq([sums[2][0], sums[2][1], sums[2][2] === sums[0][2]], [0, 0, true], "times blue, only blue: " + sums[2]);
  const k = canvas.width / 448, part = (x) => canvas.getContext("2d").getImageData(Math.round(x * k), 0, Math.round(64 * k), Math.round(64 * k));
  const plain = part(0), mirrored = part(192), smooth = part(256), n = plain.width;
  let wrong = 0, blended = new Set(), crisp = new Set();
  for (let y = 2; y < n; y += 4) for (let x = 2; x < n; x += 4) {
    const p = (y * n + x) * 4, q = (y * n + n - 1 - x) * 4;
    for (let c = 0; c < 3; c++) if (Math.abs(plain.data[p + c] - mirrored.data[q + c]) > 2) { wrong++; break; }
  }
  for (let p = 0; p < plain.data.length; p += 4) { crisp.add(plain.data.slice(p, p + 3).join()); blended.add(smooth.data.slice(p, p + 3).join()); }
  t.eq(wrong < n * n / 16 / 20, true, "a width below zero mirrors it: " + wrong + " off");
  t.eq(blended.size > crisp.size * 3, true, "smooth blends: " + crisp.size + " colours, then " + blended.size);
  // Turned a quarter clockwise: what was at (x, y) is at (n - 1 - y, x).
  const turned = part(320), added = part(384);
  let off = 0, dim = 0;
  for (let y = 2; y < n; y += 4) for (let x = 2; x < n; x += 4) {
    const p = (y * n + x) * 4, q = (x * n + n - 1 - y) * 4;
    for (let c = 0; c < 3; c++) if (Math.abs(plain.data[p + c] - turned.data[q + c]) > 2) { off++; break; }
    // Added to #204060: where the picture is, its colour and that one's.
    const over = [0x1d, 0x1b, 0x26].some((v, c) => Math.abs(plain.data[p + c] - v) > 2);
    for (let c = 0; c < 3; c++) if (Math.abs(added.data[p + c] - Math.min(255, [0x20, 0x40, 0x60][c] + (over ? plain.data[p + c] : 0))) > 3) { dim++; break; }
  }
  t.eq(off < n * n / 16 / 20, true, "an angle turns it: " + off + " off");
  t.eq(dim < n * n / 16 / 20, true, "its light is added: " + dim + " off");
  [...document.querySelectorAll("button")].find((b) => b.textContent === "Cheer").click();
  await wait(50);
  t.eq(t.texts().includes("Cheers: 1"), true, "the click ran");
};
