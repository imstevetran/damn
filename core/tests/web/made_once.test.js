// tests/screens/made_once.ely: what a debug page keeps for a dev reload
// holds the materials it made, so they're made again after the reload even
// though `made` comes back true.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(400);
  if (typeof globalThis.__elysiumKeep !== "function") { t.eq(true, true, "a release page keeps nothing"); return; }
  const before = new Set(Object.keys(sessionStorage));
  globalThis.__elysiumKeep();
  const key = Object.keys(sessionStorage).find((k) => !before.has(k));
  t.eq(key !== undefined, true, "the page keeps its state");
  const saved = JSON.parse(sessionStorage.getItem(key));
  sessionStorage.removeItem(key);
  const made = (saved.setup || []).find((s) => s[0] === "material");
  t.eq(JSON.stringify(made), '["material",["roofRed",{"color":"#d01010","roughness":0.8}]]', "with the material it made");
};
