// WHAT THE GATE DOES WITH A QUESTION THE NODE DID NOT ANSWER WHILE THE PAGES
// HOLD WORK (src/admin-login/gate.tsx).
//
// The gate asks the node every few seconds who the visitor is and whether
// the vault is open, and takes the admin pages away when the answer is no
// longer "an admin, with the vault open". A question that got NO answer is
// not that answer. While the pages hold work that exists nowhere else (a
// chain being booted: its transactions are in the page, src/lib/boot-run.ts;
// the same hold that keeps the page from reloading, src/lib/new-build-page.ts)
// they stay through it, and the question is put again. An answer is always
// taken: a visitor who is no longer an admin, or a vault that was locked,
// takes the pages away whatever they hold.
//
// Nothing here reads `window` (test/boot-told.test.mjs).

/** The node did not answer "who is this": whether the pages stay. `inside`: they are what is shown. */
export const staysThroughSilence = (inside: boolean, held: boolean): boolean => inside && held;

/** A reading as the gate takes it: one that got no answer (`undefined`) while work is held is what was last read. */
export const readingThrough = <T>(read: T | undefined, last: T | undefined, held: boolean): T | undefined => (read === undefined && held ? last : read);
