// A CLIENT PLUGIN'S TRANSACTION WHILE A ROLE IS IN USE.
//
// The person may be using the dock as another account (a role: a shared
// account, an organisation). The app's page under the dock is then told that
// account, and what its plugin sends is meant to come from it. An app's
// transaction is never signed in a role by itself: the DOCK unwinds it,
// through the auth service of each account on the stack the person entered
// (Home roles-core.ts), to the layer that answers keys, and only the dock's
// own send reaches the vault (roles-wire.ts `whyNotSent`).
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
//   NO ANSWER in the wait    NOTHING is signed, and the page's call fails
//                            with the kind `NO_ANSWER`. Who the person acts
//                            as is the dock's to say; its silence is never
//                            taken for "no role" (gofractally/psibase#3029:
//                            a send was signed as the person three seconds
//                            after a role was left, its notice still
//                            unread). The person sends again.
//
// A frame that no dock stands above asks nobody (`askedFor`), and signs as
// before: only a question that was asked is held to an answer.
//
// The dock's answer is believed for one thing only: that this frame does NOT
// sign. It can make no transaction go out from here.

import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { whereItGoes } from "./acting";
import { failure } from "./failure";
import { DOCK_APP } from "./origin";
import { toHex } from "./roles-wire";

export const ROLES_SUBMIT = "ROLES_SUBMIT";
export const ROLES_SUBMIT_REPLY = "ROLES_SUBMIT_REPLY";
/** How long the dock is waited for to say whether a role is in use. It answers in the turn it hears. ONE wait for one send: nothing is asked again. */
export const ROLE_ASK_MS = 3000;
/** How long the unwinding may take: the person may be asked on a page of each layer. */
export const ROLE_DONE_MS = 10 * 60 * 1000;

/** `answered`: the dock said it (false: it did not answer in time. Nothing is assumed of a role, and NOTHING IS SENT: `sendOrHand`, `callAnswer`). */
export type RoleSubmitted = { role: false; answered: boolean } | { role: true; answered: true; ok: true; result: "proposed" | "sent"; words: string } | { role: true; answered: true; ok: false; words: string };

/**
 * THE KIND of the failure a page's call is answered with when what it sent in a role BECAME A PROPOSAL: stable, for a
 * page to test (`kind: words`, the form of every failure with a kind, host/failure.ts). The words are the dock's.
 */
export const PROPOSED = "proposed";
/**
 * THE KIND of the failure a page's call is answered with when THE DOCK WAS ASKED who the person acts as AND DID NOT
 * ANSWER in its wait: stable, for a page to test (`kind: words`, as every failure with a kind). Nothing was signed
 * and nothing was handed over; the same send, made again, asks again.
 */
export const NO_ANSWER = "no-answer";
/** Its words: one sentence, the same wherever the dock's silence ends a send. */
export const NOT_SAID = "Home did not say who you are acting as: nothing was sent";
/**
 * HOW THE CALL OF THE PAGE THAT SENT IS ANSWERED, from what the dock said of the send. SENT (the account's own keys
 * signed what was asked for): the call's own answer. PROPOSED: NEVER as done; the call fails with the kind
 * [`PROPOSED`], so that a page that knows nothing of roles says that nothing was sent and why, and one that knows
 * the kind may say it its own way. NO ANSWER: the kind [`NO_ANSWER`]. Anything else: the dock's words, or that
 * nothing was sent.
 */
export const callAnswer = (said: RoleSubmitted | undefined): { sent: true } | { sent: false; message: string } => {
    if (said && !said.answered) return { sent: false, message: failure(NO_ANSWER, NOT_SAID) };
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

/**
 * WHO THE DOCK IS ASKED FOR before a client plugin's transaction is signed (../host-entry.ts `submit`), by where this
 * frame stands among the windows. UNDEFINED: NOBODY IS ASKED, because no dock stands above this frame's page, or the
 * send is not an app's in a role by its kind; the transaction is then signed as ever.
 *   - THE DOCK'S ONE FRAME, for a channel it carries as an app's view (`view`: that app; the page that posted is the
 *     dock's, `from`, and it is this frame's parent at the top, `atTop`): asked for that app, `carried`.
 *   - THE FRAME OF AN APP'S PAGE UNDER THE DOCK (origin.ts `underDock`: the browser lists the app's page and, at the
 *     top, the dock's): asked for the page's app.
 *   - NOBODY: a page at its own address (it is the top window, and no dock is there to ask); the dock's own send (no
 *     view, or its own); the terminal page; and the auth service of an account on the stack (`told` null: it acts for
 *     the person).
 */
export const askedFor = (at: { from: string | undefined; view: string | undefined; terminal: boolean; told: string | null | undefined; atTop: boolean; underDock: boolean }): { app: string; carried: boolean } | undefined => {
    if (at.told === null) return undefined;
    if (at.from === DOCK_APP) return at.atTop && at.view && at.view !== DOCK_APP && !at.terminal ? { app: at.view, carried: true } : undefined;
    return at.from && at.underDock ? { app: at.from, carried: false } : undefined;
};

/**
 * A CLIENT PLUGIN'S TRANSACTION, AFTER THE DOOR HAS PASSED IT: SIGNED HERE, HANDED TO THE DOCK, OR NOTHING. The
 * frame's own reading of what the dock said (../host-entry.ts `submit`).
 * `asked`: the app the dock is asked for and the way to its page (`askedFor`); undefined: nobody is asked.
 * `told`: the role account the plugin that made the transaction was told it runs as; absent: none; null: the app is
 * the auth service of an account on the stack.
 * `sign`: signs and sends with the person's key, as ever. Called once at most, and only where `whereItGoes` says so.
 * WHILE A ROLE IS IN USE the dock unwinds the send and nothing is signed here: an app's transaction never reaches the
 * vault under a role by itself. Only the dock's own `roles-send` does.
 * THE DOCK WAS ASKED AND DID NOT ANSWER: nothing is signed, whatever the plugin was told, and the call fails with the
 * kind [`NO_ANSWER`]. The asking is over then (`submitInRole` hears no more): an answer that comes later changes
 * nothing, and the page's call is answered once.
 */
export const sendOrHand = async (
    asked: { app: string; doors: RoleDoors } | undefined,
    told: string | null | undefined,
    user: string,
    transaction: { actions: { service: string; method: string; data: Uint8Array }[]; fuel: number; evidence?: unknown[]; joined?: unknown[]; terminal?: boolean },
    sign: () => Promise<{ block: number; floor: number }>,
): Promise<{ block: number; floor: number }> => {
    let dockSays: boolean | undefined;
    let said: RoleSubmitted | undefined;
    if (asked) {
        const no = whyNotHanded(transaction);
        // (What may not be handed over is not: the dock is asked with nothing, and refuses it in words.)
        said = await submitInRole(asked.doors, asked.app, user, no || !told ? [] : transaction.actions.slice(transaction.fuel), told || undefined);
        // (No answer is not "no role": `whereItGoes` is asked only what the dock SAID.)
        if (!said.answered) throw new Error(failure(NO_ANSWER, NOT_SAID));
        dockSays = said.role;
        if (said.role && no) throw new Error(`Nothing was sent: ${no}`);
    }
    // WHAT A PLUGIN MADE AS A ROLE NEVER REACHES THE VAULT WITH THE PERSON'S KEY (acting.ts).
    const goes = whereItGoes(!!told, dockSays);
    if (goes === "nothing") throw new Error(told ? "Nothing was sent: this was made for an account you act as, and the dock did not take it" : "Nothing was sent: you are acting as another account now. Load the page again");
    if (goes === "dock") {
        // (A send that became a proposal is NOT answered as done: `callAnswer`.)
        const answer = callAnswer(said);
        if (!answer.sent) throw new Error(answer.message);
        // (No block of this frame's: the transaction that went out is the dock's own send, by the account in use
        // where one person's key was enough, else the person's proposal. roles-wire.ts `whyNotSent`)
        return { block: 0, floor: 0 };
    }
    return sign();
};

// ---------------------------------------------------------------------
// THE LEGACY FRAME OF AN APP'S PAGE UNDER THE DOCK (supervisor.ts `entry`, `roleCapture`). A legacy plugin's
// transaction is made and signed inside the plugins; so the frame asks the dock BEFORE the call whether the page's
// app is used in a role, and in one it lets nothing be signed or pushed and hands over what the plugins added.
// NO ANSWER IN THE WAIT IS NEVER "NO ROLE", here as for a client plugin's send: the call does not run, and fails with
// the kind `NO_ANSWER`. A READ TOO: one answered as the person while the page is used as another account is a wrong
// answer. A frame that no dock stands above asks nobody (`roleOfCall`), and its calls run as before.

export const ROLES_ASK = "ROLES_ASK";
export const ROLES_ASK_REPLY = "ROLES_ASK_REPLY";

/**
 * The dock's page as this frame reaches it: the top window, at `dock`, the dock's origin. Not given: the origin the
 * browser lists above the app's page (the frame of an app's page under the dock). The dock's one frame gives the
 * origin of its own page, which is its parent at the top.
 */
export const dockDoors = (dock: string = window.location.ancestorOrigins[1]): RoleDoors => {
    return {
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
    };
};

/** What the dock said of an app: read strictly. Anything that is not one of the four words is "unknown": nothing runs on a word this frame does not know. */
export const roleWord = (said: unknown): "none" | "role" | "unknown" | "refused" => (said === "role" ? "role" : said === "none" ? "none" : said === "refused" ? "refused" : "unknown");

/**
 * Is `app` used in a role just now? "role": what its plugins send is the dock's to unwind. "none": no role, or the
 * app is the auth service of an account on the stack (it acts for the person). "unknown": the dock has a stack it
 * has not confirmed yet, or said something else: nothing is sent.
 */
/** What the dock answered a legacy page's frame: the word, and in a role the account its app is told (a rung of the stack). */
export type RoleOfPage = { role: "none" | "unknown" } | { role: "role"; as: string | undefined };
/** THE DOCK WILL NOT SAY, in its words: the page is not one it opened for the app. Nothing of the page's runs. */
export type RoleRefused = { role: "refused"; words: string };
/**
 * WHAT AN ASKING CAME TO: the dock's answer, its refusal, or "silent": NO ANSWER IN THE WAIT. Neither of the last two
 * is ever taken for "none".
 */
export type RoleAsked = RoleOfPage | RoleRefused | { role: "silent" };
/** THE DECISION PART, read strictly from the dock's answer. (The account told is an account, by the tree's one rule for its name: it may begin with a digit.) */
export const roleOfAnswer = (m: { role?: unknown; as?: unknown; words?: unknown } | null | undefined): RoleOfPage | RoleRefused => {
    const word = roleWord(m?.role);
    if (word === "refused") return { role: "refused", words: (typeof m?.words === "string" ? m.words.replace(/\s+/g, " ").trim().slice(0, 200) : "") || "Nothing was done" };
    return word === "role" ? { role: "role", as: typeof m?.as === "string" && accountNamePattern.test(m.as) ? m.as : undefined } : { role: word };
};
/** ONE question and ONE wait: when the wait has run out the asking is over, and an answer that comes later is not heard. */
export const roleOfPage = (app: string, doors: RoleDoors = dockDoors()): Promise<RoleAsked> =>
    new Promise((resolve) => {
        const id = `${Date.now().toString(36)}-${++asked}`;
        const end = (said: RoleAsked) => {
            stop();
            stopTimer();
            resolve(said);
        };
        const stop = doors.hear((data) => {
            const m = data as { type?: unknown; id?: unknown; role?: unknown; as?: unknown; words?: unknown } | null;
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
 * NO ANSWER IN THE WAIT, at the first asking or a later one, is not asked about again: the call is refused with the
 * kind `NO_ANSWER`, the sentence a send fails with. THE DOCK'S REFUSAL is the call's, in the dock's words.
 * Undefined: refused.
 */
export const roleForCall = async (app: string, refuse: (words: string) => void, doors: RoleDoors = dockDoors(), ask: typeof roleOfPage = roleOfPage): Promise<RoleOfPage | undefined> => {
    let said = await ask(app, doors);
    for (let again = 0; said.role === "unknown" && again < ROLE_KNOWN.tries; ++again) {
        await new Promise<void>((go) => void doors.timer(go, ROLE_KNOWN.ms));
        said = await ask(app, doors);
    }
    if (said.role === "none" || said.role === "role") return said;
    refuse(said.role === "silent" ? failure(NO_ANSWER, NOT_SAID) : said.role === "refused" ? said.words : STILL_CONFIRMING);
    return undefined;
};
/**
 * THE ROLE A LEGACY PAGE'S CALL RUNS IN (supervisor.ts `entry`), asked for each call. ONLY THE FRAME OF AN APP'S PAGE
 * UNDER THE DOCK ASKS (`under`: origin.ts `underDock`; `app`: the page's, never the dock's own). Any other page has
 * no dock above it: NOBODY IS ASKED, and its call runs with no role, as ever. Undefined: refused (`roleForCall`).
 */
export const roleOfCall = (app: string | undefined, under: boolean, refuse: (words: string) => void, doors?: RoleDoors, ask?: typeof roleOfPage): Promise<RoleOfPage | undefined> =>
    app && app !== DOCK_APP && under ? roleForCall(app, refuse, doors, ask) : Promise.resolve({ role: "none" });

/** Hands the dock what a legacy call's plugins added, and waits for how it ended. */
export const handToDock = async (app: string, actions: { service: string; method: string; data: string }[], as?: string, doors: RoleDoors = dockDoors()): Promise<{ sent: true } | { sent: false; message: string }> => {
    if (!actions.length) return { sent: false, message: "Nothing was sent: what was to be sent could not be read" };
    const said = await submitInRole(doors, app, undefined, actions.map((a) => ({ service: a.service, method: a.method, data: Uint8Array.from(a.data.match(/../g) ?? [], (pair) => parseInt(pair, 16)) })), as);
    return callAnswer(said);
};
