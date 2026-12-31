// tests/screens/inspected.dnx: Damn's dev tools sit in one dock (its
// steps through the changes and the inspector's button), which folds away.
// The inspector closes with the mouse and Esc, long values are shortened and
// open in full, and a filter picks rows by name. A release build has no
// inspector.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// Waits until `ok()` holds, up to 5 seconds: a busy computer (CI, or the
// suite running several programs at once) can take longer than a frame.
const until = async (ok) => {
  for (let i = 0; i < 100 && !ok(); i++) await wait(50);
};
export default async (t) => {
  await wait(100);
  const badge = document.querySelector(".ely-inspect-button");
  if (!badge) { t.eq(document.querySelector(".ely-inspector"), null, "a release build has no inspector"); return; }
  const panel = document.querySelector(".ely-inspector");
  t.eq(badge.getAttribute("aria-label"), "Open the inspector", "the badge opens it");
  t.eq(badge.textContent, "Inspect", "and says what it does");
  t.eq(badge.title.includes("Alt+Shift+D"), true, "with its shortcut in the tooltip");
  const dock = document.querySelector(".ely-dock");
  t.eq(dock.contains(badge), true, "it's in the dev tools' dock");
  const bar = dock.querySelector(".ely-timebar");
  t.eq(bar === null || bar.hidden, true, "the steps show once something changes");
  document.querySelector("button.ely-button").click();
  await wait(50);
  t.eq(dock.querySelector(".ely-timebar").hidden, false, "now they do");
  t.eq(dock.querySelector(".ely-timebar-label").textContent, "1 of 1 Inspected · Button onClick", "saying what each change was");
  t.eq(dock.querySelector(".ely-timebar button").title, "Undo the last change", "its arrows say what they do");
  const mark = dock.querySelector(".ely-dock-mark");
  mark.click();
  t.eq(badge.getBoundingClientRect().width, 0, "the mark folds the dock away");
  mark.click();
  t.eq(badge.getBoundingClientRect().width > 0, true, "and opens it again");
  badge.click();
  await wait(50);
  t.eq(panel.hidden, false, "it's open");
  t.eq(badge.getAttribute("aria-label"), "Close the inspector", "and the badge now closes it");
  const b = badge.getBoundingClientRect(), p = panel.getBoundingClientRect();
  await wait(250);
  const b2 = badge.getBoundingClientRect();
  t.eq(b2.right <= p.left, true, "the dock is beside the panel, not under it");
  const long = panel.querySelector("details[data-key='$rooms']");
  t.eq(long !== null, true, "a long value is folded");
  t.eq(long.querySelector("summary").textContent.includes("characters"), true, "and says how long it is");
  long.open = true;
  // (The panel may be drawn again meanwhile: the value is read afresh.)
  const full = () => panel.querySelector("details[data-key='$rooms'] pre")?.textContent ?? "";
  await until(() => full().includes("garden shed"));
  t.eq(full().includes("garden shed"), true, "opened, it shows all of it");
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
