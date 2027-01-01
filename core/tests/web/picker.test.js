// tests/screens/picker.dnx in the browser: a Picker is a labelled select
// showing its value; choosing an option tells the app.
export default async (t) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const narrow = document.querySelectorAll(".ely-picker")[2];
  t.eq(Math.round(narrow.getBoundingClientRect().width), 120, "a Picker given a width keeps it in a Row");
  const larger = document.querySelectorAll("select")[1];
  t.eq(getComputedStyle(larger).fontSize, "28px", "size sets its text");
  t.eq(getComputedStyle(larger.closest("label")).fontSize, "28px", "and its label");
  const sel = document.querySelector("select");
  t.eq(!!sel, true, "a Picker is a select");
  t.eq([...sel.options].map((o) => o.textContent).join(","), "Small,Medium,Large", "its options");
  t.eq(sel.value, "Medium", "it shows its value");
  t.eq(sel.closest("label").textContent.startsWith("Size"), true, "its label names it");
  sel.value = "Large";
  sel.dispatchEvent(new Event("change", { bubbles: true }));
  await wait(50);
  t.eq(t.texts().includes("Chosen: Large"), true, "choosing tells the app");
  t.eq(document.querySelector("select").value, "Large", "and it shows the new value");
};
