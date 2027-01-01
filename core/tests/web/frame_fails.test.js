// tests/screens/frame_fails.dnx: a frame that fails is told to app.onError,
// with its line in a debug build, once; the game stops and the app goes on.
const until = async (ok) => { for (let i = 0; i < 100 && !ok(); i++) await new Promise((r) => setTimeout(r, 50)); };
export default async (t) => {
  const frames = () => Number(t.texts()[1].replace("Frames: ", ""));
  await until(() => frames() > 2);
  t.eq(t.texts()[0], "Told: nothing yet", "at start");
  t.click("Break");
  await until(() => t.texts()[0] !== "Told: nothing yet");
  const told = t.texts()[0], what = "Told: panic: position 7 is outside the list (it has 2 items), ";
  t.eq([what + "frame_fails.dnx 16", what + "no file 0"].includes(told), true, "told, with its line unless it's released: " + told);
  const at = frames();
  await new Promise((r) => setTimeout(r, 300));
  t.eq(frames(), at, "the game stopped");
  const canvas = document.querySelector("canvas.ely-game");
  t.eq([...canvas.getContext("2d").getImageData(Math.round(canvas.width / 2), Math.round(canvas.height / 2), 1, 1).data].slice(0, 3), [0, 255, 0], "with its last picture");
};
