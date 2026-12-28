// told_errors.elyx in the browser: an error in a click reaches app.onError.
export default async (t) => {
  t.eq(t.texts(), ["Told: nothing yet"], "at start");
  t.click("Break");
  await new Promise((r) => setTimeout(r, 50));
  t.eq(t.texts(), ["Told: panic: position 5 is outside the list (it has 3 items)"], "after the click");
};
