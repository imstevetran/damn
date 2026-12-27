// tests/screens/nav_query.elyx in the browser: nav.path() leaves the query
// out, nav.query() reads it, and nav.leave goes to an address in this tab
// (no new window: a popup blocker can't stop it after an await).
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(50);
  const texts = () => [...document.querySelectorAll("p")].map((p) => p.textContent);
  t.eq(texts().join(" | "), "path / | id none", "no query at first");
  location.hash = "#/done?checkout_id=7&note=a+b";
  await wait(200);
  t.eq(texts().join(" | "), "path /done | id 7", "the path without its query, and the query");
  let opened = 0;
  const open = window.open;
  window.open = () => { opened++; return null; };
  document.querySelector("button.ely-button").click();
  await wait(200);
  window.open = open;
  t.eq(opened, 0, "nav.leave opens no new window");
  t.eq(location.hash, "#/paid?checkout_id=9", "it goes there in this tab");
  t.eq(texts().join(" | "), "path /paid | id 9", "and the app reads the new address");
};
