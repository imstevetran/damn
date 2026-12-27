// tests/screens/slider_step.elyx in Chrome: a value between steps lands on one.
export default async (t) => {
  const s = document.querySelector('input[type="range"]');
  t.eq(s.step, "0.25", "the step is the input's");
  s.value = "7.3";
  s.dispatchEvent(new Event("input"));
  await new Promise((r) => setTimeout(r, 50));
  t.eq(t.texts()[0], "hour 7.25", "the value on the nearest step");
};
