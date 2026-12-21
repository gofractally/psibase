// THE SUPERVISOR'S FRAME ASKS THE DOCK, BEFORE IT SIGNS WHAT AN APP'S PLUGIN SENDS: IS A ROLE IN USE? (`ROLES_SUBMIT`;
// Supervisor ui/src/host/roles-submit.ts, which waits three seconds for the answer and then goes on as with no role.)
// WHO MAY ASK, and what is answered before the stack is read. main.ts goes on from what this hands it: the rung, the
// actions, the unwinding.
//
// WHO ASKS: a window of the supervisor's own origin that is
//   - THE DOCK'S ONE SUPERVISOR FRAME (its parent is the dock's page). It carries the dock's channels: to the apps the
//     dock shows, and for what the person does in the dock's own page (Add in the store's list), which is sent by the
//     plugin of an app that need not have a frame under the dock; or
//   - the frame of the page of an app the dock shows (its parent is that app's slot), for that app.
// Anybody else is answered nothing.
//
// AN APP THAT HAS NO FRAME UNDER THE DOCK, asked for by the dock's own frame while no role is in use and nothing holds
// a send: "no role", AT ONCE. It is what the frame concludes by itself when nobody answers (it signs as the person), and
// with the answer it does not wait its three seconds first. While a role is in use, or a send is held, such an app is
// answered nothing, as before: what the frame then does is its own (nothing that a plugin made as a role is signed
// with the person's key).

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
    /** The words a send is held with, whatever the stack says (roles-core.ts `sendHold`); null: nothing holds it. */
    held(): string | null;
    /** A role is in use: somebody is signed in, and has entered one. */
    inRole(): boolean;
};

/** The question, where the stack is to answer it: what was asked, as it came, and the way to answer. */
export type SubmitQuestion = { id: string; app: string; user?: unknown; as?: unknown; actions?: unknown; back(more: object): void };

/**
 * `ROLES_SUBMIT`, heard. Undefined: nothing more is to be done (it is not that question; it is not from a window that
 * may ask it, and nothing was answered; or it was answered here: a send that is held is refused in the hold's words,
 * and with no role in use the answer is "no role"). Else the question of an app that has a frame, while a role is in
 * use: the stack answers it.
 */
export const submitAsked = (event: Heard, at: SubmitAt): SubmitQuestion | undefined => {
    const m = event.data as { type?: unknown; id?: unknown; app?: unknown; user?: unknown; as?: unknown; actions?: unknown } | null;
    if (!m || m.type !== ROLES_SUBMIT || typeof m.id !== "string" || event.origin !== at.supervisor() || !event.source) return undefined;
    const source = event.source as { parent?: unknown; postMessage(message: unknown, origin: string): void };
    const id = m.id;
    const back = (more: object) => source.postMessage({ type: ROLES_SUBMIT_REPLY, id, ...more }, event.origin);
    if (!at.isApp(m.app)) return undefined;
    const app = m.app;
    const slot = at.slotOf(app);
    const parent = source.parent;
    if (!slot) {
        // (Only the dock's own frame asks for an app that has no frame: no page of that app is there to have one.)
        if (parent === at.page && at.held() === null && !at.inRole()) back({ role: false });
        return undefined;
    }
    // (From the dock's own supervisor frame, a frame of this page's; or from the frame of the page of an app the dock
    // shows, whose parent is that app's slot, as the browser has it.)
    if (parent !== at.page && parent !== slot) return undefined;
    // (A role left unasked whose notice is not acknowledged, or a stack the frame has not confirmed yet: nothing is
    // sent meanwhile. Asked BEFORE the stack is: the stack of a role that was left is already empty.)
    const held = at.held();
    if (held) {
        back({ role: true, done: true, ok: false, words: held });
        return undefined;
    }
    if (!at.inRole()) {
        back({ role: false });
        return undefined;
    }
    return { id, app, user: m.user, as: m.as, actions: m.actions, back };
};
