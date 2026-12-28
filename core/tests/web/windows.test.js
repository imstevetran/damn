// tests/screens/windows.elyx in the browser: screen.openWindow opens the
// app's own address for the path, sized as a popup when given a size, and a
// blocked window goes to the path in this one instead.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(50);
  const texts = () => [...document.querySelectorAll("p")].map((p) => p.textContent);
  const buttons = [...document.querySelectorAll("button.ely-button")];
  const open = window.open;
  const calls = [];
  const fake = {};
  window.open = (url, name, features) => { calls.push([url, name, features]); return fake; };
  buttons[0].click();
  await wait(100);
  t.eq(calls.length, 1, "one window opened");
  t.eq(calls[0][0], location.origin + location.pathname + "#/map", "at the app's own address for the path");
  t.eq(calls[0][2], "popup,width=640,height=480", "as a popup of that size");
  t.eq(fake.opener, null, "the new window can't reach back to this one");
  t.eq(texts().join(" | "), "path / | map true", "it says it opened one, and this window stays");
  // Blocked: the browser gives no window.
  window.open = () => null;
  buttons[1].click();
  await wait(100);
  window.open = open;
  t.eq(location.hash, "#/notes", "a blocked window goes there in this one");
  t.eq(texts().join(" | "), "path /notes | notes false", "and says no window opened");
};
