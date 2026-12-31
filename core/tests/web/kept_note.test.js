// kept_note.dnx in the browser: storage keeps the note in localStorage, and
// finds one kept while the language was called Elysium.
localStorage.setItem("elysium:note", "From before");
export default async (t) => {
  const tick = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  t.eq(t.texts(), ["Kept: From before"], "what was kept before the rename");
  t.type(document.querySelector("input"), "Buy milk");
  t.click("Keep");
  await tick();
  t.eq(t.texts(), ["Kept: Buy milk"], "kept");
  t.eq(localStorage.getItem("damn:note"), "Buy milk", "in localStorage");
  t.click("Forget");
  await tick();
  t.eq(t.texts(), ["Nothing kept yet"], "forgotten");
  t.eq(localStorage.getItem("damn:note"), null, "gone from localStorage");
  t.eq(localStorage.getItem("elysium:note"), null, "so the old one can't come back");
};
