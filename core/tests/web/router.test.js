// tests/screens/router.elyx in the browser: routes drawn by the address,
// their parts, nested routes, the fallback, and addresses encoded once.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(50);
  const texts = () => [...document.querySelectorAll("p")].map((p) => p.textContent).join(" | ");
  t.eq(texts(), "Top | Home", "the route of /");
  const link = (name) => [...document.querySelectorAll("a")].find((a) => a.textContent === name);
  t.eq(link("Oak").getAttribute("href"), "#/house/Oak%20Lane/plans", "a space in a Link is encoded");
  t.eq(link("Search").getAttribute("href"), "#/search?q=salt%20%26%20pepper", "a Link's query is encoded on");
  link("Oak").click();
  await wait(100);
  t.eq(texts(), "Top | House Oak Lane | Plans of Oak Lane", "a nested route, its parts decoded once");
  location.hash = "#/house/Oak%20Lane/roof";
  await wait(200);
  t.eq(texts(), "Top | House Oak Lane | No such part", "a nested fallback");
  location.hash = "#/somewhere/else";
  await wait(200);
  t.eq(texts(), "Top | Not found /somewhere/else", "the fallback");
  location.hash = "#/";
  await wait(200);
  link("Search").click();
  await wait(100);
  t.eq(texts(), "Top | Looking for salt & pepper", "the query, decoded");
};
