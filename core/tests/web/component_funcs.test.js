// A component's own functions: `func` sees its state and props and a
// handler that calls it changes the state; `async func` may await, and the
// screen shows what it changes after the await.
const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
export default async (t) => {
  await frames();
  t.eq(t.texts(), ["Count: 0", "ready"], "a func draws a label from state");
  t.click("Add");
  await frames();
  t.eq(t.texts(), ["Count: 2", "ready"], "a func a button calls changes the state");
  t.click("Load");
  await new Promise((r) => setTimeout(r, 100));
  await frames();
  t.eq(t.texts(), ["Count: 42", "loaded"], "an async func awaits, then changes the state");
};
