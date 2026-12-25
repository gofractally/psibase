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
// WHO ASKS: a window of the supervisor's own origin that is the frame of a page of an app THE DOCK ITSELF OPENED, for
// that app:
//   - the page of an app the dock shows (its parent is that app's slot); or
//   - a page the dock put up in its own window (`putUp`): the page of an approval, or the page of the layer in turn
//     of a send in a role (the account's own sign-in service). Such a page has a frame of its own like any other,
//     and its app need not have a slot under the dock. (Seen on a node, 2026-12-22: left without an answer it was
//     taken for "no role" before; refused, the layer's page could read nothing, and a send that needs several
//     approvals could not be proposed.)
// It is answered one of three words:
//   "role"     what its plugins send is the dock's to unwind, as the account named (`as`);
//   "none"     no role is in use, or the app is the auth service of an account on the stack in use: it acts for the
//              person;
//   "unknown"  a stack the frame has not confirmed yet: nothing is sent meanwhile, and the frame asks again.
// ANYBODY ELSE IS REFUSED, IN WORDS: a fourth word, "refused", with `words` (`NOT_OPENED`). A frame of the supervisor's
// under a page the dock did not open for the app it names (a slot whose page went to another app's address by itself;
// a page the dock put up, asking for another app than its own). Nothing of that page's runs, and it is told nothing
// of the stack. (A frame that does not know the word reads it as "unknown", and runs nothing either.)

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
    /** The windows of the pages of `app` that the dock put up in its own window just now (an approval's page, the page of the layer in turn); none: an empty list. */
    putUp(app: string): readonly unknown[];
    /** What `app` is in the stack in use just now (roles-core.ts `roleWordFor`; "unknown" too while a role that was left has its notice up, and before the network has said who is signed in). */
    word(app: string): { role: "none" | "unknown" } | { role: "role"; as: string };
};

/** What a window that is not the frame of a page the dock opened for the named app is refused with. (A read is refused too: so "done", not "sent".) */
export const NOT_OPENED = "Nothing was done: this page was not opened by Home";

/** `ROLES_ASK`, heard, and answered where it is to be. */
export const roleAsked = (event: Heard, at: AskAt): void => {
    const m = event.data as { type?: unknown; id?: unknown; app?: unknown } | null;
    if (!m || m.type !== ROLES_ASK || typeof m.id !== "string" || event.origin !== at.supervisor() || !event.source || !at.isApp(m.app)) return;
    const source = event.source as { parent?: unknown; postMessage(message: unknown, origin: string): void };
    const id = m.id;
    const back = (more: object) => source.postMessage({ type: ROLES_ASK_REPLY, id, ...more }, event.origin);
    const slot = at.slotOf(m.app);
    const opened = (!!slot && source.parent === slot) || at.putUp(m.app).includes(source.parent);
    // (Told so, never left to wait: and BEFORE the stack is read, which is not this window's to learn.)
    if (!opened) return back({ role: "refused", words: NOT_OPENED });
    const word = at.word(m.app);
    back({ role: word.role, ...(word.role === "role" ? { as: word.as } : {}) });
};
