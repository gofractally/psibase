// THE SUPERVISOR'S FRAME ASKS THE DOCK, BEFORE IT SIGNS WHAT AN APP'S PLUGIN SENDS: IS A ROLE IN USE? (`ROLES_SUBMIT`;
// Supervisor ui/src/host/roles-submit.ts, which waits three seconds for the answer, and with none signs nothing: the
// page's call fails, saying that the dock did not answer.)
// WHO MAY ASK, and what is answered before the stack is read. main.ts goes on from what this hands it: the rung, the
// actions, the unwinding.
//
// A QUESTION THAT IS WELL FORMED IS ALWAYS ANSWERED, IN THE CALL THAT HEARS IT. Well formed: from a window of the
// supervisor's own origin, with its number, naming an app. A dock that said nothing would be a fault of the dock's
// that the person meets as a send that fails after three seconds, with no reason the dock could give. What is not
// well formed is answered nothing: there is no question to answer, or nobody to answer it to.
//
// WHO ASKS: a window of the supervisor's own origin that is
//   - THE DOCK'S ONE SUPERVISOR FRAME (its parent is the dock's page). It carries the dock's channels: to the apps the
//     dock shows, and for what the person does in the dock's own page (Add in the store's list), which is sent by the
//     plugin of an app that need not have a frame under the dock; or
//   - the frame of the page of an app the dock shows (its parent is that app's slot), for that app; or
//   - the frame of a page the dock put up IN ITS OWN WINDOW (`putUp`), for that page's app: the page of an approval,
//     or the page of the layer in turn of a send in a role (the account's own sign-in service, which sends the
//     proposal as the person). Its app need not have a slot under the dock. It is answered as a slot's page is.
//     (Seen on a node, 2026-12-22: left without an answer it was signed for as the person after three seconds
//     before; refused, a send that needs several approvals could not be proposed.)
// ANYBODY ELSE IS REFUSED, IN WORDS (`NOT_OPENED_HERE`): a frame of the supervisor's under a page the dock did not
// open for the app it names (a slot whose page went to another app's address by itself; a page the dock put up,
// asking for another app than its own). Nothing is signed for it, and the stack is not read for it.
//
// AN APP THAT HAS NO FRAME UNDER THE DOCK, asked for by the dock's own frame, IS ANSWERED AS EVERY OTHER IS:
//   - nothing holds a send, no role in use: "no role". The frame signs as the person, without a wait.
//   - A SEND IS HELD (a role that was left with its notice not acknowledged, or a role not confirmed yet): refused in
//     the hold's words, exactly as an app that has a frame is. Nothing is signed, at once or after any wait.
//   - A ROLE IS IN USE: refused, in words that name the account acted as (`notAsYourself`). What the dock's own page
//     sends for an app without a frame is not unwound through a role, and it is not signed as the person while the
//     person acts as somebody else.

export const ROLES_SUBMIT = "ROLES_SUBMIT";
export const ROLES_SUBMIT_REPLY = "ROLES_SUBMIT_REPLY";

/** A message as a listener is handed it: the three members of a `MessageEvent` that are read. */
export type Heard = { data: unknown; origin: string; source: unknown };

/** What the dock knows when it is asked. */
export type SubmitAt = {
    /** The supervisor's own origin. */
    supervisor(): string;
    /** The dock's page: its window. */
    page: unknown;
    isApp(name: unknown): name is string;
    /** The window of the slot of an app that has a frame under the dock; undefined or null: it has none. */
    slotOf(app: string): unknown;
    /** The windows of the pages of `app` that the dock put up in its own window just now (an approval's page, the page of the layer in turn); none: an empty list. */
    putUp(app: string): readonly unknown[];
    /** The words a send is held with, whatever the stack says (roles-core.ts `sendHold`); null: nothing holds it. */
    held(): string | null;
    /** The account acted as, as the dock names it to the person (somebody is signed in, and has entered a role); null: no role is in use. */
    acting(): string | null;
};

/** The question, where the stack is to answer it: what was asked, as it came, and the way to answer. */
export type SubmitQuestion = { id: string; app: string; user?: unknown; as?: unknown; actions?: unknown; back(more: object): void };

/** What a window that is neither the dock's own frame nor the frame of a page the dock opened for the named app is refused with. */
export const NOT_OPENED_HERE = "Nothing was sent: this page was not opened by Home";
/** What a send of the dock's own page, for an app that has no frame, is refused with while a role is in use. */
export const notAsYourself = (name: string): string => `Nothing was sent: you are acting as ${name}, and this can only be done as yourself`;

/**
 * `ROLES_SUBMIT`, heard. Undefined: nothing more is to be done (it is not that question, or not well formed, and
 * nothing was answered; or it was answered here: a window that may not ask is refused, a send that is held is refused
 * in the hold's words, with no role in use the answer is "no role", and for an app that has no frame a role in use is
 * a refusal). Else the question of an app that has a frame, or a page of its own in the dock's window, while a role
 * is in use: the stack answers it.
 */
export const submitAsked = (event: Heard, at: SubmitAt): SubmitQuestion | undefined => {
    const m = event.data as { type?: unknown; id?: unknown; app?: unknown; user?: unknown; as?: unknown; actions?: unknown } | null;
    if (!m || m.type !== ROLES_SUBMIT || typeof m.id !== "string" || event.origin !== at.supervisor() || !event.source) return undefined;
    const source = event.source as { parent?: unknown; postMessage(message: unknown, origin: string): void };
    const id = m.id;
    const back = (more: object) => source.postMessage({ type: ROLES_SUBMIT_REPLY, id, ...more }, event.origin);
    /** Refused, in words: the frame signs nothing, and ends the call of whoever sent with them. */
    const refuse = (words: string) => back({ role: true, done: true, ok: false, words });
    if (!at.isApp(m.app)) return undefined;
    const app = m.app;
    const slot = at.slotOf(app);
    const parent = source.parent;
    /** The frame of a page of this app's that the dock put up in its own window. */
    const up = at.putUp(app).includes(parent);
    // (From the dock's own supervisor frame, a frame of this page's; from the frame of the page of an app the dock
    // shows, whose parent is that app's slot, as the browser has it; or from the frame of a page of the app's that
    // the dock put up in its own window. Any other window is told so, never left to wait.)
    if (parent !== at.page && (!slot || parent !== slot) && !up) {
        refuse(NOT_OPENED_HERE);
        return undefined;
    }
    // (A role left unasked whose notice is not acknowledged, or a stack the frame has not confirmed yet: nothing is
    // sent meanwhile. Asked BEFORE the stack is: the stack of a role that was left is already empty.)
    const held = at.held();
    if (held) {
        refuse(held);
        return undefined;
    }
    const acting = at.acting();
    if (acting === null) {
        back({ role: false });
        return undefined;
    }
    // (No frame under the dock, and no page of its own in the dock's window: the dock's own page sent it, and that
    // is not unwound through a role.)
    if (!slot && !up) {
        refuse(notAsYourself(acting));
        return undefined;
    }
    return { id, app, user: m.user, as: m.as, actions: m.actions, back };
};
