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
//   no role                  the transaction is signed and sent as before
//   a role                   NOTHING is signed here. The dock is handed the
//                            app's actions (the broker's fuel prefix left
//                            out: the person's own send pays for itself) and
//                            the app's call waits until the dock says how it
//                            ended.
//   no answer in time        UNDER THE DOCK (the app's page's own frame):
//                            NOTHING IS SENT. There the person's key signs
//                            only on the dock's word that no role is in use
//                            (`frameSubmit`, below; ./acting.ts `whereItGoes`).
//                            In the dock's own frame: as for no role, unless
//                            the plugin was told a role (then nothing is sent).
//
// The dock's answer is believed for one thing only: that this frame does NOT
// sign. It can make no transaction go out from here.

import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { whereItGoes } from "./acting";
import type { HostTransaction } from "./consent";
import { DOCK_APP, serviceFromOrigin, underDock } from "./origin";
import { toHex } from "./roles-wire";

export const ROLES_SUBMIT = "ROLES_SUBMIT";
export const ROLES_SUBMIT_REPLY = "ROLES_SUBMIT_REPLY";
/** How long the dock is waited for to say whether a role is in use. It answers in the turn it hears. */
export const ROLE_ASK_MS = 3000;
/** How long the unwinding may take: the person may be asked on a page of each layer. */
export const ROLE_DONE_MS = 10 * 60 * 1000;

/** `answered`: the dock said it (false: it did not answer in time, and no role is assumed). */
export type RoleSubmitted = { role: false; answered: boolean } | { role: true; answered: true; ok: true; result: "proposed" | "sent"; words: string } | { role: true; answered: true; ok: false; words: string };

/**
 * THE KIND of the failure a page's call is answered with when what it sent in a role BECAME A PROPOSAL: stable, for a
 * page to test (`kind: words`, the form of every failure with a kind, host/failure.ts). The words are the dock's.
 */
export const PROPOSED = "proposed";
/**
 * HOW THE CALL OF THE PAGE THAT SENT IS ANSWERED, from what the dock said of the send. SENT (the account's own keys
 * signed what was asked for): the call's own answer. PROPOSED: NEVER as done; the call fails with the kind
 * [`PROPOSED`], so that a page that knows nothing of roles says that nothing was sent and why, and one that knows
 * the kind may say it its own way. Anything else: the dock's words, or that nothing was sent.
 */
export const callAnswer = (said: RoleSubmitted | undefined): { sent: true } | { sent: false; message: string } => {
    if (!said?.role) return { sent: false, message: "Nothing was sent: the dock did not take it for the account you act as" };
    if (!said.ok) return { sent: false, message: said.words || "Nothing was sent" };
    if (said.result === "sent") return { sent: true };
    return { sent: false, message: `${PROPOSED}: ${said.words || "Proposed, waiting for approval"}` };
};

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
/** `as`: the account the plugin that made the actions was told (a rung of the stack); the dock unwinds from that rung down. */
export const submitInRole = (doors: RoleDoors, app: string, user: string | undefined, actions: { service: string; method: string; data: Uint8Array }[], as?: string): Promise<RoleSubmitted> =>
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
        doors.post({ type: ROLES_SUBMIT, id, app, ...(user === undefined ? {} : { user }), ...(as === undefined ? {} : { as }), actions: actions.map((a) => ({ service: a.service, method: a.method, data: toHex(a.data) })) });
    });

/** The dock's page as a frame reaches it: the top window, at the origin `dock`, and no other window or origin. */
const doorsTo = (dock: string): RoleDoors => ({
    post: (message) => window.top?.postMessage(message, dock),
    hear: (heard) => {
        const on = (event: MessageEvent) => {
            if (event.source === window.top && event.origin === dock) heard(event.data);
        };
        window.addEventListener("message", on);
        return () => window.removeEventListener("message", on);
    },
    timer: (then, ms) => {
        const t = setTimeout(then, ms);
        return () => clearTimeout(t);
    },
});

// ---------------------------------------------------------------------
// THE `submit` A SUPERVISOR FRAME GIVES THE HOST OF CLIENT PLUGINS (./frame.ts `Legacy.submit`): ONE FUNCTION FOR BOTH
// FRAMES, the host-only one (../host-entry.ts) and the older one (../main.ts), so that the rule is written once.
//
// WHO IS ASKED, after the door passed the transaction (./frame.ts `sign`, ./consent.ts) and before anything is signed:
//   - by the dock's ONE frame, for a channel it carries for an app (`view`: the app; the origin is the dock's, and
//     its page is this frame's parent at the top): the dock;
//   - by the frame of an app's page UNDER THE DOCK (./origin.ts `underDock`: the page came to a frame of its own; the
//     page library is the page's own code, and a page need not use it): the dock, at the origin the browser lists
//     above the page;
//   - at a page's own address: NOBODY. No dock is above it, and nothing is waited for.
//   (An auth service of an account on the stack acts for the person, `told` null: signed as ever, nobody is asked.)
//
// UNDER THE DOCK THE PERSON'S KEY SIGNS FOR A PAGE'S PLUGIN ONLY ON THE DOCK'S WORD THAT NO ROLE IS IN USE
// (gofractally/psibase#2935). A role: nothing is signed, and the page's call fails in words. No answer in time
// (`ROLE_ASK_MS`): NOTHING IS SENT either, and a later answer changes nothing (the question is over). (Until this
// rule the older frame signed there without asking, and the host-only frame signed where the dock was silent.)

/** What a page's call fails with where the dock shows a role and the page's plugin was told the person. */
export const ACTING_NOW = "Nothing was sent: you are acting as another account now. Load the page again";
/** ... where the plugin was told a role account and the dock did not take what it made. */
export const NOT_TAKEN = "Nothing was sent: this was made for an account you act as, and the dock did not take it";
/**
 * ... where the page's frame is under the dock and the dock did not say in time whether a role is in use. NOTHING WAS
 * SENT, in the form of the refusals above: a plain failure, never the kind of an outcome that is not known
 * (./background.ts), and never marked as sent (./failure.ts).
 */
export const DOCK_SILENT = "Nothing was sent: Home did not answer. Try again";

/** What the node said of a transaction that was signed and pushed (../supervisor.ts `hostSubmit`). */
type Receipt = { block: number; floor: number };
/** The legacy supervisor's part: the one path from a client plugin's transaction to the key store. */
type Signer = { hostSubmit(origin: string, user: string, transaction: HostTransaction): Promise<Receipt> };

/**
 * `signer`: the legacy supervisor, asked for ONLY where the transaction is signed here (the host-only frame loads it
 * then). `told`: ./frame.ts `Legacy.submit`.
 */
export const frameSubmit =
    (signer: () => Promise<Signer>) =>
    async (origin: string, user: string, transaction: HostTransaction, told?: string | null): Promise<Receipt> => {
        const from = serviceFromOrigin(origin);
        const carried = from === DOCK_APP && window.parent === window.top && transaction.view !== undefined && transaction.view !== DOCK_APP && !transaction.terminal;
        const under = from !== DOCK_APP && underDock();
        const app = told === null ? undefined : carried ? transaction.view : under ? from : undefined;
        let dockSays: boolean | undefined;
        let said: RoleSubmitted | undefined;
        if (app) {
            const no = whyNotHanded(transaction);
            // (What may not be handed over is not: the dock is asked with nothing, and refuses it in words.)
            said = await submitInRole(doorsTo(carried ? origin : window.location.ancestorOrigins[1]), app, user, no || !told ? [] : transaction.actions.slice(transaction.fuel), told || undefined);
            dockSays = said.answered ? said.role : undefined;
            if (said.role && no) throw new Error(`Nothing was sent: ${no}`);
        }
        // WHAT A PLUGIN MADE AS A ROLE NEVER REACHES THE VAULT WITH THE PERSON'S KEY (./acting.ts).
        const goes = whereItGoes(!!told, dockSays, under);
        if (goes === "nothing") throw new Error(told ? NOT_TAKEN : dockSays === true ? ACTING_NOW : DOCK_SILENT);
        if (goes === "dock") {
            // (A send that became a proposal is NOT answered as done: `callAnswer`.)
            const answer = callAnswer(said);
            if (!answer.sent) throw new Error(answer.message);
            // (No block of this frame's: the transaction that went out is the dock's, as the person.)
            return { block: 0, floor: 0 };
        }
        return (await signer()).hostSubmit(origin, user, transaction);
    };

// ---------------------------------------------------------------------
// THE LEGACY FRAME OF AN APP'S PAGE UNDER THE DOCK (supervisor.ts `entry`, `roleCapture`). A legacy plugin's
// transaction is made and signed inside the plugins; so the frame asks the dock BEFORE the call whether the page's
// app is used in a role, and in one it lets nothing be signed or pushed and hands over what the plugins added.

export const ROLES_ASK = "ROLES_ASK";
export const ROLES_ASK_REPLY = "ROLES_ASK_REPLY";

/** The dock's page as this frame reaches it: the top window, at the origin the browser lists above the app's page. */
const dockDoors = (): RoleDoors => doorsTo(window.location.ancestorOrigins[1]);

/** What the dock said of an app: read strictly. Anything that is not one of the three words is "none" only from a dock that did not answer. */
export const roleWord = (said: unknown): "none" | "role" | "unknown" => (said === "role" ? "role" : said === "none" ? "none" : "unknown");

/**
 * Is `app` used in a role just now? "role": what its plugins send is the dock's to unwind. "none": no role, or the
 * app is the auth service of an account on the stack (it acts for the person). "unknown": the dock has a stack it
 * has not confirmed yet, or said something else: nothing is sent. "silent": NO ANSWER IN TIME. Whether a role is in
 * use is then not known: the call runs (what it reads is the person's own, as ever) and NOTHING OF IT IS SIGNED OR
 * PUSHED (../supervisor.ts `entry`), as for a client plugin's transaction under the dock (`frameSubmit`): the
 * person's key signs there only on the dock's word that no role is in use (gofractally/psibase#2935).
 */
/** What the dock answered a legacy page's frame: the word, and in a role the account its app is told (a rung of the stack). */
export type RoleOfPage = { role: "none" | "unknown" | "silent" } | { role: "role"; as: string | undefined };
/** THE DECISION PART, read strictly from the dock's answer. (The account told is an account, by the tree's one rule for its name: it may begin with a digit.) */
export const roleOfAnswer = (m: { role?: unknown; as?: unknown } | null | undefined): RoleOfPage => {
    const word = roleWord(m?.role);
    return word === "role" ? { role: "role", as: typeof m?.as === "string" && accountNamePattern.test(m.as) ? m.as : undefined } : { role: word };
};
export const roleOfPage = (app: string, doors: RoleDoors = dockDoors()): Promise<RoleOfPage> =>
    new Promise((resolve) => {
        const id = `${Date.now().toString(36)}-${++asked}`;
        const end = (said: RoleOfPage) => {
            stop();
            stopTimer();
            resolve(said);
        };
        const stop = doors.hear((data) => {
            const m = data as { type?: unknown; id?: unknown; role?: unknown; as?: unknown } | null;
            if (m && m.type === ROLES_ASK_REPLY && m.id === id) end(roleOfAnswer(m));
        });
        const stopTimer = doors.timer(() => end({ role: "silent" }), ROLE_ASK_MS);
        doors.post({ type: ROLES_ASK, id, app });
    });

/** How often, and how far apart, a dock that says "unknown" is asked again before a page's call is refused. */
export const ROLE_KNOWN = { tries: 24, ms: 250 };
/** What a page's call is refused with where the dock still does not know. */
export const STILL_CONFIRMING = "The account you act as is still being confirmed. Try again in a moment";
/**
 * THE ROLE A PAGE'S CALL RUNS IN, ONCE THE DOCK KNOWS IT. The dock says "unknown" while it confirms its stack, and it
 * confirms it again each time an account's members change: the very moment a page that heard the same event calls
 * to read again. So "unknown" is asked again, a bounded number of times (the calls of this tab wait in their queue
 * meanwhile, which is right: nothing runs as anybody until it is known), and only then is the call refused, in
 * words, through `refuse`: THE ANSWER GOES TO THE CALLER ITSELF. (No call is in progress yet, so nothing else knows
 * whom to answer: sent the usual way the refusal was lost and the page waited for ever. Seen 2026-12-14.)
 * Undefined: refused.
 */
export const roleForCall = async (app: string, refuse: (words: string) => void, doors: RoleDoors = dockDoors(), ask: typeof roleOfPage = roleOfPage): Promise<RoleOfPage | undefined> => {
    let said = await ask(app, doors);
    for (let again = 0; said.role === "unknown" && again < ROLE_KNOWN.tries; ++again) {
        await new Promise<void>((go) => void doors.timer(go, ROLE_KNOWN.ms));
        said = await ask(app, doors);
    }
    if (said.role !== "unknown") return said;
    refuse(STILL_CONFIRMING);
    return undefined;
};

/** Hands the dock what a legacy call's plugins added, and waits for how it ended. */
export const handToDock = async (app: string, actions: { service: string; method: string; data: string }[], as?: string, doors: RoleDoors = dockDoors()): Promise<{ sent: true } | { sent: false; message: string }> => {
    if (!actions.length) return { sent: false, message: "Nothing was sent: what was to be sent could not be read" };
    const said = await submitInRole(doors, app, undefined, actions.map((a) => ({ service: a.service, method: a.method, data: Uint8Array.from(a.data.match(/../g) ?? [], (pair) => parseInt(pair, 16)) })), as);
    return callAnswer(said);
};
