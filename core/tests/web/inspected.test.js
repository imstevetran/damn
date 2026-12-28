// tests/screens/inspected.elyx: the inspector closes with the mouse and Esc,
// its badge says what it does, long values are shortened and open in full,
// and a filter picks rows by name. A release build has no inspector.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(100);
  const badge = document.querySelector(".ely-inspect-button");
  if (!badge) { t.eq(document.querySelector(".ely-inspector"), null, "a release build has no inspector"); return; }
  const panel = document.querySelector(".ely-inspector");
  t.eq(badge.getAttribute("aria-label"), "Open the inspector", "the badge opens it");
  t.eq(badge.textContent, "Inspect · Elysium", "and says what it is");
  t.eq(badge.title.includes("Alt+Shift+D"), true, "with its shortcut in the tooltip");
  document.querySelector("button.ely-button").click();
  await wait(50);
  const bar = document.querySelector(".ely-timebar");
  t.eq(bar.querySelector(".ely-devtool-tag").textContent, "Debug · step through changes", "the time bar says what it is");
  t.eq(bar.querySelector("span").textContent, "change 1 of 1: Inspected Button onClick", "and what each change was");
  t.eq(bar.children[1].title, "Undo the last change", "its arrows say what they do");
  badge.click();
  await wait(50);
  t.eq(panel.hidden, false, "it's open");
  t.eq(badge.getAttribute("aria-label"), "Close the inspector", "and the badge now closes it");
  const b = badge.getBoundingClientRect(), p = panel.getBoundingClientRect();
  t.eq(b.right <= p.left, true, "the badge is beside the panel, not under it");
  const long = panel.querySelector("details[data-key='$rooms']");
  t.eq(long !== null, true, "a long value is folded");
  t.eq(long.querySelector("summary").textContent.includes("characters"), true, "and says how long it is");
  long.open = true;
  await wait(50);
  t.eq(long.querySelector("pre").textContent.includes("garden shed"), true, "opened, it shows all of it");
  await wait(600);
  t.eq(panel.querySelector("details[data-key='$rooms']").open, true, "and stays open as the panel is drawn again");
  const filter = panel.querySelector(".ely-inspector-filter");
  filter.value = "count";
  filter.dispatchEvent(new Event("input"));
  await wait(50);
  t.eq(panel.querySelector("details[data-key='$rooms']"), null, "the filter hides what isn't named so");
  t.eq(panel.textContent.includes("count"), true, "and keeps what is");
  panel.querySelector(".ely-inspector-close").click();
  t.eq(panel.hidden, true, "the close button closes it");
  badge.click();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  t.eq(panel.hidden, true, "so does Esc");
  badge.click();
  badge.click();
  t.eq(panel.hidden, true, "and the badge");
};
