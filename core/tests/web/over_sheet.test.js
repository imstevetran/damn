// over_sheet.dnx in the browser: views after a Sheet are drawn over it.
export default async (t) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const at = (x, y) => document.elementFromPoint(x, y);
  const box = document.querySelector(".ely-sheet").getBoundingClientRect();
  const [x, y] = [box.left + 40, box.top + 60];
  t.eq(!!at(x, y).closest('[aria-label="dialog"]'), true, "the dialog is over the sheet");
  t.click("Close");
  await wait(60);
  t.eq(!!at(x, y).closest(".ely-sheet"), true, "the sheet is over what's before it");
  const after = [...document.querySelectorAll("button")].find((b) => b.textContent === "After").getBoundingClientRect();
  t.eq(at(after.left + after.width / 2, after.top + after.height / 2).textContent, "After", "a view after the sheet is over it");
  const done = [...document.querySelectorAll("button")].filter((b) => b.textContent === "Done");
  done[0].click();
  await wait(120);
  t.eq(t.texts()[0], "Told: done", "a function that ends with a timer");
  done[1].click();
  await wait(120);
  t.eq(t.texts()[0], "Told: async done", "and an async one");
  const c = document.querySelector("canvas"), p = document.createElement("canvas");
  p.width = p.height = 1;
  const middle = () => {
    p.getContext("2d").drawImage(c, c.width / 2, c.height / 2, 1, 1, 0, 0, 1, 1);
    return [...p.getContext("2d").getImageData(0, 0, 1, 1).data];
  };
  // (Once it's drawn: a busy computer takes its time.)
  for (let i = 0; i < 100 && middle()[3] === 0; i++) await wait(50);
  t.eq(middle(), [255, 0, 0, 255], "a data: picture is drawn");
};
