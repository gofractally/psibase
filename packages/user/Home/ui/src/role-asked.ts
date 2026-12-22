// A LEGACY PAGE'S FRAME ASKS THE DOCK, BEFORE EACH CALL OF ITS PAGE: IS THIS APP USED IN A ROLE JUST NOW? (`ROLES_ASK`;
// Supervisor ui/src/host/roles-submit.ts `roleOfPage`, which waits three seconds for the answer, and with none runs
// nothing of the page's, a read no more than a send: the page's call fails, saying that the dock did not answer.)
// WHO MAY ASK, and what is answered. What the app is in the stack in use is main.ts's to say (`word`): this file only
// decides who is told it.
//
// A QUESTION THAT IS WELL FORMED IS ALWAYS ANSWERED, IN THE CALL THAT HEARS IT. Well formed: from a window of the
// supervisor's own origin, with its number, naming an app. What is not well formed is answered nothing: there is no
// question to answer, or nobody to answer it to.
//
// WHO ASKS: the frame of the page of an app the dock shows (a window of the supervisor's own origin whose parent is
// that app's slot), for that app. It is answered one of three words:
//   "role"     what its plugins send is the dock's to unwind, as the account named (`as`);
//   "none"     no role is in use, or the app is the auth service of an account on the stack in use: it acts for the
//              person;
//   "unknown"  a stack the frame has not confirmed yet: nothing is sent meanwhile, and the frame asks again.
// ANYBODY ELSE IS REFUSED, IN WORDS: a fourth word, "refused", with `words` (`NOT_OPENED`). A frame of the supervisor's
// under a page the dock did not put in the slot of the app it names (a slot whose page went to another app's address
// by itself). Nothing of that page's runs, and it is told nothing of the stack. (A frame that does not know the word
// reads it as "unknown", and runs nothing either. The pages the dock opens in its own window for an approval have no
// such frame: they are carried by the dock's own. One that had would be refused here too.)

import type { Heard } from "./submit-asked";

export const ROLES_ASK = "ROLES_ASK";
export const ROLES_ASK_REPLY = "ROLES_ASK_REPLY";

/** What the dock knows when it is asked. */
export type AskAt = {
    /** The supervisor's own origin. */
    supervisor(): string;
    isApp(name: unknown): name is string;
    /** The window of the slot of an app that has a frame under the dock; undefined or null: it has none. */
    slotOf(app: string): unknown;
    /** What `app` is in the stack in use just now (roles-core.ts `roleWordFor`; "unknown" too while a role that was left has its notice up, and before the network has said who is signed in). */
    word(app: string): { role: "none" | "unknown" } | { role: "role"; as: string };
};

/** What a window that is not the frame of the named app's page under the dock is refused with. (A read is refused too: so "done", not "sent".) */
export const NOT_OPENED = "Nothing was done: this page was not opened by Home";

/** `ROLES_ASK`, heard, and answered where it is to be. */
export const roleAsked = (event: Heard, at: AskAt): void => {
    const m = event.data as { type?: unknown; id?: unknown; app?: unknown } | null;
    if (!m || m.type !== ROLES_ASK || typeof m.id !== "string" || event.origin !== at.supervisor() || !event.source || !at.isApp(m.app)) return;
    const source = event.source as { parent?: unknown; postMessage(message: unknown, origin: string): void };
    const id = m.id;
    const back = (more: object) => source.postMessage({ type: ROLES_ASK_REPLY, id, ...more }, event.origin);
    const slot = at.slotOf(m.app);
    // (Told so, never left to wait: and BEFORE the stack is read, which is not this window's to learn.)
    if (!slot || source.parent !== slot) return back({ role: "refused", words: NOT_OPENED });
    const word = at.word(m.app);
    back({ role: word.role, ...(word.role === "role" ? { as: word.as } : {}) });
};
