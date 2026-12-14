// A CLIENT PLUGIN'S TRANSACTION WHILE A ROLE IS IN USE.
//
// The person may be using the dock as another account (a role: a shared
// account, an organisation). The app's page under the dock is then told that
// account, and what its plugin sends is meant to come from it. This frame
// signs only as the person, so it cannot send that: the DOCK unwinds it,
// through the auth service of each account on the stack the person entered
// (Home roles-core.ts), down to what the person signs.
//
// So, AFTER the door has passed the transaction exactly as it does for the
// person (host/consent.ts, untouched) and BEFORE anything is signed, the frame
// that serves the app's page asks the dock's page (the top window) whether a
// role is in use. That frame is the dock's ONE frame, where the dock carries
// the app's channel (its parent is the dock's page), or the app's page's own
// frame under the dock (host/origin.ts `underDock`):
//
//   no role (or no answer)   the transaction is signed and sent as before
//   a role                   NOTHING is signed here. The dock is handed the
//                            app's actions (the broker's fuel prefix left
//                            out: the person's own send pays for itself) and
//                            the app's call waits until the dock says how it
//                            ended.
//
// The dock's answer is believed for one thing only: that this frame does NOT
// sign. It can make no transaction go out from here.

import { toHex } from "./roles-wire";

export const ROLES_SUBMIT = "ROLES_SUBMIT";
export const ROLES_SUBMIT_REPLY = "ROLES_SUBMIT_REPLY";
/** How long the dock is waited for to say whether a role is in use. It answers in the turn it hears. */
export const ROLE_ASK_MS = 3000;
/** How long the unwinding may take: the person may be asked on a page of each layer. */
export const ROLE_DONE_MS = 10 * 60 * 1000;

/** `answered`: the dock said it (false: it did not answer in time, and no role is assumed). */
export type RoleSubmitted = { role: false; answered: boolean } | { role: true; answered: true; ok: true; result: "proposed" | "sent"; words: string } | { role: true; answered: true; ok: false; words: string };

/** What the frame needs of the browser (tests give their own). */
export type RoleDoors = {
    /** Posts to the dock's page. */
    post(message: object): void;
    /** Hears the dock's page (messages of its origin, from the top window, and no other); returns the way to stop. */
    hear(heard: (data: unknown) => void): () => void;
    timer(then: () => void, ms: number): () => void;
};

/** What may be handed over as it is. Evidence and joined transactions are of the person's own send: a role's send carries neither. */
export const whyNotHanded = (t: { evidence?: unknown[]; joined?: unknown[]; terminal?: boolean }): string | undefined =>
    t.terminal
        ? "the terminal page does not send in a role"
        : t.evidence?.length
          ? "a transaction with evidence attached cannot be sent in a role"
          : t.joined?.length
            ? "a joined transaction cannot be sent in a role"
            : undefined;

let asked = 0;
/**
 * Asks the dock, and where a role is in use hands it the send and waits for the end.
 * `actions`: the app's own, without the fuel prefix.
 */
export const submitInRole = (doors: RoleDoors, app: string, user: string, actions: { service: string; method: string; data: Uint8Array }[]): Promise<RoleSubmitted> =>
    new Promise((resolve) => {
        const id = `${Date.now().toString(36)}-${++asked}`;
        let inRole = false;
        const end = (said: RoleSubmitted) => {
            stop();
            stopTimer();
            resolve(said);
        };
        const stop = doors.hear((data) => {
            const m = data as { type?: unknown; id?: unknown; role?: unknown; done?: unknown; ok?: unknown; result?: unknown; words?: unknown } | null;
            if (!m || m.type !== ROLES_SUBMIT_REPLY || m.id !== id) return;
            const words = typeof m.words === "string" ? m.words.replace(/\s+/g, " ").trim().slice(0, 200) : "";
            if (m.role !== true) {
                // ("No role" is heard only as the FIRST answer: once the dock took the send, nothing is signed here.)
                if (!inRole) end({ role: false, answered: true });
                return;
            }
            if (!inRole) {
                inRole = true;
                stopTimer();
                stopTimer = doors.timer(() => end({ role: true, answered: true, ok: false, words: "the dock did not say how the send ended" }), ROLE_DONE_MS);
            }
            if (m.done !== true) return;
            if (m.ok === true && (m.result === "proposed" || m.result === "sent")) end({ role: true, answered: true, ok: true, result: m.result, words });
            else end({ role: true, answered: true, ok: false, words: words || "it was not sent" });
        });
        let stopTimer = doors.timer(() => end({ role: false, answered: false }), ROLE_ASK_MS);
        doors.post({ type: ROLES_SUBMIT, id, app, user, actions: actions.map((a) => ({ service: a.service, method: a.method, data: toHex(a.data) })) });
    });
