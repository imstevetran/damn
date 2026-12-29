// tests/screens/popup.elyx in Chrome: a popup that comes back to the app's
// own address, a closed one (simulated), and tab messages.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (f, ms) => { for (let i = 0; i < ms / 50; i++) { if (f()) return; await wait(50); } };
export default async (t) => {
  // The popup loads this same page: it has nothing to test there.
  if (window.opener) return;
  await wait(50);
  t.click("Sign in");
  await until(() => t.texts()[0] !== "none", 5000);
  t.eq(t.texts()[0], "ok /signed-in a b&c", "the popup's return, decoded once");
  t.click("Closed");
  await until(() => t.texts()[0].startsWith("simulated"), 2000);
  t.eq(t.texts()[0], "simulated closed", "a simulated popup the user closed");
  t.click("Covered");
  await until(() => document.querySelector(".ely-popup-cover"), 2000);
  const cover = document.querySelector(".ely-popup-cover");
  t.eq(cover && cover.getAttribute("role"), "alertdialog", "the app is covered while the popup is open");
  t.eq(cover.textContent.startsWith("Finish in the other window"), true, "with the text given");
  t.eq(document.activeElement.textContent, "Show it", "the keyboard's focus on it");
  cover.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  await until(() => t.texts()[0].startsWith("covered"), 2000);
  t.eq([t.texts()[0], document.querySelector(".ely-popup-cover")], ["covered closed", null], "Escape cancels: the popup closes and the cover goes");
  t.click("Simulate");
  await wait(100);
  t.eq(t.texts()[1], "heard 2", "a message from another tab runs the handler and redraws");
  t.click("Tell");
  // (A popup that just closed can take a moment to leave the count.)
  await until(() => t.texts()[2] === "tabs 1 sent 1", 3000);
  t.eq(t.texts()[2], "tabs 1 sent 1", "one tab, and what it sent");
};
