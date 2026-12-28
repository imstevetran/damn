// examples/share_notes.elyx in the browser: share.file downloads the notes.
export default async (t) => {
  const got = [];
  const click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (!this.download) return click.call(this);
    got.push(fetch(this.href).then((r) => r.text()).then((s) => [this.download, s]));
  };
  [...document.querySelectorAll("button")].find((b) => b.textContent === "Share notes").click();
  await new Promise((r) => setTimeout(r, 100));
  HTMLAnchorElement.prototype.click = click;
  t.eq(await Promise.all(got), [["notes.txt", "Oak Lane: two floors, the attic needs a ladder."]], "the notes, downloaded");
  t.eq(t.texts().at(-1), "Shared", "a page gives no path");
  // share.link: the browser's share sheet, with the address and its title.
  const shared = [];
  const had = Object.getOwnPropertyDescriptor(Navigator.prototype, "share");
  Object.defineProperty(navigator, "share", { configurable: true, value: (data) => { shared.push(data); return Promise.resolve(); } });
  [...document.querySelectorAll("button")].find((b) => b.textContent === "Share link").click();
  await new Promise((r) => setTimeout(r, 50));
  delete navigator.share;
  if (had) Object.defineProperty(Navigator.prototype, "share", had);
  t.eq(shared, [{ url: "https://example.com/house/3", title: "Oak Lane" }], "the link, to the share sheet");
  t.eq(t.texts().at(-1), "Link shared", "it went");
};
