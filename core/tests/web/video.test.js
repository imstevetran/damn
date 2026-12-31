// examples/video/player.dnx in the browser: a video goes where `time` says,
// plays, says where it is, and ends.
const until = async (f) => {
  for (let i = 0; i < 100 && !f(); i++) await new Promise((r) => setTimeout(r, 50));
  return f();
};
export default async (t) => {
  const v = document.querySelector("video");
  const button = () => document.querySelector("button.ely-button");
  const word = (w) => [...document.querySelectorAll(".ely-card")].find((c) => c.textContent === w);
  const said = () => [...document.querySelectorAll("p")].map((p) => p.textContent).join(" ");
  t.eq(await until(() => v.readyState >= 1 && Math.round(v.duration)), 4, "it's ready: " + (v.error && v.error.message));
  t.eq(v.paused, true, "it waits for playing");
  t.eq(v.preservesPitch, true, "voices keep their pitch");
  word("two").click();
  t.eq(await until(() => !v.seeking && v.currentTime === 2), true, "a click on a word goes to it");
  // (Muted, so no browser holds it back for a click.)
  Object.defineProperty(v, "muted", { get: () => true, set() {} });
  v.setAttribute("muted", "");
  HTMLMediaElement.prototype.__lookupSetter__("muted").call(v, true);
  button().click();
  t.eq(await until(() => v.currentTime > 2.3), true, "it plays");
  t.eq(button().textContent, "Pause", "and the app knows");
  word("two").click();
  t.eq(await until(() => v.currentTime >= 2 && v.currentTime < 2.3), true, "the same word again, while it plays");
  v.pause();
  t.eq(await until(() => button().textContent === "Play"), true, "paused by something else: onPlaying says so");
  word("three").click();
  button().click();
  t.eq(await until(() => v.ended), true, "to the end");
  t.eq(await until(() => button().textContent === "Play"), true, "onEnd");
  button().click();
  t.eq(await until(() => !v.ended && v.currentTime > 0 && v.currentTime < 3), true, "and again from its start");
};
