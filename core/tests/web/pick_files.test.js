// tests/screens/pick_files.elyx in the browser: files.pick opens the
// browser's chooser with the types and several files allowed, and the app
// gets each file's name, type, size and bytes; so do a drop on a view
// (with a ring while files are over it) and a paste.
export default async (t) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const bytes = (n) => new Uint8Array(Array.from({ length: n }, (_, i) => i % 256));
  const list = (...files) => { const dt = new DataTransfer(); for (const f of files) dt.items.add(f); return dt; };
  const said = () => t.texts().find((x) => /^(nothing|picked|dropped|pasted)/.test(x));

  [...document.querySelectorAll("button")].find((b) => b.textContent.includes("Choose photos")).click();
  await wait(20);
  const input = document.querySelector("input[type=file]");
  t.eq(!!input, true, "a click opens the browser's chooser");
  t.eq(input.accept, "image/*,.pdf", "with the types it takes");
  t.eq(input.multiple, true, "and several files");
  input.files = list(new File([bytes(300)], "receipt.png", { type: "image/png" }), new File([bytes(5)], "note.pdf", { type: "application/pdf" })).files;
  input.dispatchEvent(new Event("change"));
  await wait(100);
  t.eq(said(), "picked 2: receipt.png note.pdf 300", "the app gets the picked files");
  t.eq(document.querySelector("input[type=file]"), null, "and the chooser goes away");

  const card = document.querySelector(".ely-card");
  const dt = list(new File([bytes(260)], "lunch.jpg", { type: "image/jpeg" }));
  card.dispatchEvent(new DragEvent("dragenter", { dataTransfer: dt, bubbles: true, cancelable: true }));
  t.eq(card.classList.contains("ely-drop-over"), true, "files over a view that takes them show a ring");
  card.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true }));
  await wait(100);
  t.eq(card.classList.contains("ely-drop-over"), false, "the ring goes when they're dropped");
  t.eq(said(), "dropped 1: lunch.jpg image/jpeg last 3", "the app gets the dropped file, every byte");

  document.dispatchEvent(new ClipboardEvent("paste", { clipboardData: list(new File([bytes(9)], "image.png", { type: "image/png" })), bubbles: true, cancelable: true }));
  await wait(100);
  t.eq(said(), "pasted 1: image.png image/png 9 first 0", "a pasted picture goes to the view that takes pastes");
};
