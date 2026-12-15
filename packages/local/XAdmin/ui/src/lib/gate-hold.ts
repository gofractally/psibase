// THE GATE'S THIRD ANSWER: NOT KNOWN (src/admin-login/gate.tsx).
//
// The gate asks the node every few seconds who the visitor is and whether
// the vault is open. There are three answers, not two:
//
//   yes        an admin, and the vault is open: the admin pages
//   no         not an admin, or the vault is locked: a screen (sign-in,
//              enrolment), and the pages go, whatever they hold
//   NOT KNOWN  the node did not answer: the question got no reply, or the
//              reading of the vault got none
//
// Not known is neither of the others. Pages that are shown STAY AS THEY
// ARE: somebody who was signed in with the vault open is not thrown to a
// sign-in screen that says "This node is locked" by one dropped reading.
// The node is asked again, soon; after a few tries the page says so in
// words and goes on asking. While it is not known the pages take no press
// and ask nothing new (nothing is sent as an admin by a page that does not
// know it is one), except pages that hold work which is nowhere else (a
// chain being booted: src/lib/boot-run.ts), which keep their own controls.
// With no pages shown, none is drawn on it and no sign-in screen says the
// node is locked: the page says the node is not answering, and asks again.
//
// Nothing here reads `window` (test/gate-not-known.test.mjs).

/** What a round of the gate's questions came to: no answer, or the screen the node's answer is for. `vaultKnown`: for "admin", whether the reading of the vault got an answer. */
export type GateRead = "silent" | { screen: string; vaultKnown: boolean };

/** What the gate does with it. "answer": the answer is taken. "keep": the pages stay as they are. "unreachable": the node is not answering, and nothing is shown on its word. */
export const afterRead = (inside: boolean, read: GateRead): "answer" | "keep" | "unreachable" =>
    read !== "silent" && (read.screen !== "admin" || read.vaultKnown) ? "answer" : inside ? "keep" : "unreachable";

/** After this many rounds without an answer the page says so. */
export const TRIES = 3;
export const NOT_KNOWN = "This node did not answer. Trying again…";
/** `quiet`: the rounds in a row that got no answer. */
export const notKnownWords = (quiet: number): string | undefined => (quiet >= TRIES ? NOT_KNOWN : undefined);

/** Whether the pages take no press now. `held`: they hold work that is nowhere else. */
export const pagesTakeNoPress = (quiet: number, held: boolean): boolean => quiet > 0 && !held;
