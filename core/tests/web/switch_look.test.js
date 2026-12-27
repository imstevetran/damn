// A Switch on the web: a track and a knob at the end of its row (as Flutter,
// SwiftUI and Compose draw one), still a checkbox with role="switch".
const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
export default async (t) => {
  await frames();
  const row = document.querySelector(".ely-switch");
  const box = row.querySelector("input");
  t.eq([box.type, box.getAttribute("role")], ["checkbox", "switch"], "still a checkbox a screen reader calls a switch");
  const cs = getComputedStyle(box);
  t.eq([cs.appearance, cs.width, cs.height, cs.borderTopLeftRadius], ["none", "44px", "26px", "13px"], "a rounded track");
  const label = row.querySelector("span").getBoundingClientRect(), track = box.getBoundingClientRect(), whole = row.getBoundingClientRect();
  t.eq(label.left < track.left && Math.round(whole.right - track.right) === 0, true, "the label first, the switch at the row's end");
  const knob = () => getComputedStyle(box, "::before").transform;
  t.eq(knob(), "none", "the knob starts at the left");
  box.click();
  await new Promise((r) => setTimeout(r, 300));
  t.eq(t.texts().includes("on"), true, "a click turns it on");
  t.eq(getComputedStyle(box).backgroundColor, "rgb(46, 125, 50)", "on: the theme's primary");
  t.eq(knob(), "matrix(1, 0, 0, 1, 18, 0)", "on: the knob slides across");
};
