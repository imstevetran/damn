// tests/screens/printing.elyx in the browser: which views go on paper, and
// screen.print() opening the browser's print dialog.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export default async (t) => {
  await wait(50);
  const text = (s) => [...document.querySelectorAll("p")].find((p) => p.textContent === s);
  const header = text("Order 1042");
  t.eq(Boolean(header && header.classList.contains("ely-printonly")), true, "a printOnly view is marked");
  t.eq(getComputedStyle(header).display, "none", "it doesn't show on the screen");
  t.eq(Boolean(getComputedStyle(text("2 coffees")).display !== "none"), true, "the rest shows");
  const button = [...document.querySelectorAll("button")].find((b) => b.textContent === "Print");
  t.eq(Boolean(button.classList.contains("ely-noprint")), true, "a printed={false} view is marked");
  const rules = [...document.styleSheets].flatMap((s) => { try { return [...s.cssRules]; } catch (_) { return []; } });
  const paper = rules.find((r) => r.media && r.media.mediaText === "print");
  t.eq(Boolean(paper && paper.cssText.includes(".ely-noprint") && paper.cssText.includes("none")), true, "on paper it's left out");
  let asked = 0;
  window.print = () => { asked++; };
  button.click();
  await wait(100);
  t.eq(asked, 1, "screen.print() opens the print dialog");
  t.eq(Boolean(text("sent to the printer")), true, "and says it did");
};
