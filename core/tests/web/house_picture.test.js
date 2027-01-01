// examples/house_picture.dnx in the browser: a button takes the game
// view's picture (game.snapshot) and offers it as a download (share.file).
export default async (t) => {
  const got = [];
  const click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (!this.download) return click.call(this);
    got.push(fetch(this.href).then((r) => r.arrayBuffer()).then((b) => [this.download, [...new Uint8Array(b.slice(0, 4))]]));
  };
  [...document.querySelectorAll("button")].find((b) => b.textContent === "Download picture").click();
  // (Once it came: a busy computer takes its time.)
  for (let i = 0; i < 100 && !got.length; i++) await new Promise((r) => setTimeout(r, 50));
  await new Promise((r) => setTimeout(r, 100));
  HTMLAnchorElement.prototype.click = click;
  const files = await Promise.all(got);
  t.eq(files.map((f) => f[0]), ["house.png"], "one download, by its name");
  t.eq(files[0][1], [0x89, 0x50, 0x4e, 0x47], "a PNG");
  t.eq(/^A picture of \d+ bytes$/.test(t.texts().at(-1)), true, "the function got the bytes");
};
