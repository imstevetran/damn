// examples/server/passkeys in Chrome, with a virtual authenticator: a
// passkey made through the page is checked by the server, then signs in;
// a second sign-in counts on.
const wait = async (want, what) => {
  for (let i = 0; i < 150; i++) {
    const text = [...document.querySelectorAll("p")].map((p) => p.textContent).join(" | ");
    if (text.includes(want)) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(what + ": " + [...document.querySelectorAll("p")].map((p) => p.textContent).join(" | "));
};
const click = (label) => [...document.querySelectorAll("button")].find((b) => b.textContent === label).click();
await wait("No passkey yet", "the page at first");
click("Make a passkey");
await wait("Passkey made", "making a passkey");
click("Sign in");
await wait("Signed in as ann", "signing in");
click("Sign in");
await wait("Signed in as ann", "signing in again");
