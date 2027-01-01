import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// A value handed from one of the vault's documents to another that does not
// share its storage: the vault's own page to a frame in a partition, or a
// frame to the vault's page (gofractally/psibase#2334, #2380).
//
// The node keeps it for the vault's host in a cookie that no script reads
// (HttpOnly, `__Host-`, SameSite=Strict, two minutes), through two routes
// that every host has for itself and that take requests from that host
// alone:
//
//   PUT  /common/transit/<slot>        body: the value (text/plain, at most
//                                      2,048 characters of A-Z a-z 0-9 - _ .)
//   POST /common/transit/<slot>/take   answers the value and clears it; 404
//                                      when there is none. One use.
//
// NOTHING IN THE VAULT'S CODE READS OR WRITES THESE VALUES AS COOKIES: a
// frame's script was once seen not to find a cookie the vault's page had
// just written, while the frame's requests carried it. Everything that
// crosses this way is either sealed to a key only its reader has (the
// one-time key of a grant, what a passkey unlocked, the one-time key of an
// account's signing key for the frame under the sign-in pages: `signer`,
// enter/transport.ts "the carried key") or is not secret (the
// note that an account was chosen for an app, and the sign-in page's note
// that its record has an app entered as an account: enter/again.ts).

export type Slot = "key" | "chosen" | "entered" | "pk" | "signer";

export const MAX_VALUE = 2048;
const VALUE = /^[A-Za-z0-9._-]+$/;

/** Leaves `value` for the one who takes `slot`. Throws if the node did not keep it. */
export const put = async (slot: Slot, value: string): Promise<void> => {
    if (value.length === 0 || value.length > MAX_VALUE || !VALUE.test(value)) throw new Error("not a value that can be handed over");
    const reply = await fetch(`/common/transit/${slot}`, {
        method: "PUT",
        headers: { "Content-Type": "text/plain" },
        body: value,
        credentials: "same-origin",
        cache: "no-store",
    });
    if (reply.status !== 204 && !reply.ok) throw new Error(`the value could not be handed over (${reply.status})`);
};

/** What was left under `slot`, once: nothing if there is none, or it could not be asked for. */
export const take = async (slot: Slot): Promise<string | undefined> => {
    try {
        const reply = await fetch(`/common/transit/${slot}/take`, { method: "POST", credentials: "same-origin", cache: "no-store" });
        if (reply.status !== 200) return undefined;
        const value = await reply.text();
        return value.length > 0 && value.length <= MAX_VALUE && VALUE.test(value) ? value : undefined;
    } catch {
        return undefined;
    }
};

/**
 * EVERYTHING THAT IS IN TRANSIT AT THIS HOST ENDS NOW, and not when each value's time is up (two minutes for a slot
 * above; half an hour, ten, five and two minutes for the kinds below): the ONE request a sign-out makes for it. The
 * node clears a host's transit values where that host's session is ended, and takes that request from the host's
 * own origin. EVERY SLOT THE REQUEST CARRIES ENDS, of every app and every account: the node cannot tell whose a
 * value is. What a round of another app's had waiting here, in another tab, ends with it. AND ONLY WHAT THE REQUEST
 * CARRIES: a value the browser does not send with a request of the document that asks is not reached, and ends when
 * its time is up. So do the slots of one request that CommonApi's sign-out does not take: how many of one request it
 * takes, and which of them it leaves where a request names more, is CommonApi's rule, written once, there.
 *
 * Asked by an account's sign-out of this browser on the sign-in page (passkey/ops.ts `pk/forget-account`) and by the
 * dock's sign-out as an account, IN ONE PLACE: the frame's page asks as that request comes, before its worker is told
 * of it, and the worker asks nothing (frame.ts). A signed sign-in that waits here for an app is a text the node takes
 * by its signature and its time, and no epoch judges it (gofractally/psibase#3641).
 *
 * THE NODE ENDS A SLOT BY ITS NAME, AND THE BROWSER DOES SO WHEN IT HAS THE NODE'S ANSWER: the answer names each slot
 * the request carried, and what is under that name then goes. So a value left under one of those names AFTER this
 * request was made and before its answer came goes with the rest (the one-time key the dock's frame leaves anew as
 * the dock's page starts again: `otk`, below). Whoever left it finds it gone and begins that step again. The dock's
 * sign-out does not wait for the answer, and a document that leaves a value does not know of another document's open
 * request.
 *
 * THE REQUEST IS MADE AS THIS IS CALLED, and the browser is asked to let it outlive the document that made it
 * (`keepalive`): a caller that does not wait for the node's answer has asked all the same, and its frame may be
 * taken away at once. IT FAILS NOTHING: where the node is not reached or refuses, this ends as where it answered,
 * and what is in transit ends when its time is up. A browser that is off-line signs an account out too.
 */
export const endInTransit = async (): Promise<void> => {
    try {
        await fetch("/common/end-session", { method: "POST", credentials: "same-origin", cache: "no-store", keepalive: true });
    } catch {
        // (Not reached: said above.)
    }
};

// ---------------------------------------------------------- one per app
//
// A sign-up or sign-in that goes by pages of other hosts, and may take many
// minutes (gofractally/psibase#2390): what the vault's documents hand each
// other is kept ONE PER APP, so that two apps' rounds in two tabs do not
// meet, and nothing of it travels through the pages in between.
//
//   PUT  /common/transit/<kind>/<app>
//   POST /common/transit/<kind>/<app>/take      once
//   POST /common/transit/<kind>/<app>/peek      `otk` only: read and left
//
//   otk    the one-time public key (the request of the vault's frame under
//          the app's pages): 256 characters, half an hour
//   keys   the sealed keys and the sealed one-time key: 1,024, ten minutes
//   login  the account's signed sign-in for the app: 1,024, five minutes
//   intent the note of what the vault's passkey page is asked for
//          (passkey/intent.ts): 256, two minutes. ONE PER VISIT to that
//          page, not per app: the name after it is made from the visit's
//          own address, so two tabs on their way there do not meet.
//
// THE APP IN THE NAME IS THIS ORIGIN'S OWN WORD: the node only checks that
// one of the vault's documents asks. A frame names the app from the origin
// of the page that holds it, as the browser gives it, never from a message.

export type Kind = "otk" | "keys" | "login" | "intent";
export const KIND_MAX: Record<Kind, number> = { otk: 256, keys: 1024, login: 1024, intent: 256 };
const APP = appNamePattern;

/**
 * Whether `name` may name an APP's slot. Never the supervisor's or the
 * vault's own host: the slot named for the supervisor holds what is for
 * the supervisor itself (below), and nothing that takes its app's name from
 * the page above it, or from a request, may reach that slot by saying
 * "supervisor". It is reached by `putOwnLogin` and `takeOwnLogin`, whose
 * path is fixed, and by nothing else.
 */
export const isAppName = (name: unknown): name is string => typeof name === "string" && APP.test(name) && name !== OWN && name !== "vault";
const OWN = "supervisor";

/** Leaves `value` under `kind` for `app`. False if it is not a value that fits, or the node did not keep it. */
export const putFor = (kind: Kind, app: string, value: string): Promise<boolean> => (isAppName(app) ? putAt(kind, app, value) : Promise.resolve(false));

const putAt = async (kind: Kind, app: string, value: string): Promise<boolean> => {
    if (value.length === 0 || value.length > KIND_MAX[kind] || !VALUE.test(value)) return false;
    try {
        const reply = await fetch(`/common/transit/${kind}/${app}`, {
            method: "PUT",
            headers: { "Content-Type": "text/plain" },
            body: value,
            credentials: "same-origin",
            cache: "no-store",
            // THE REQUEST OUTLIVES THE DOCUMENT THAT MADE IT. The frame under an app's page leaves its one-time key
            // and answers the page at once (enter/frame.ts `begin`); the page then removes the frame and goes to
            // the sign-in page, and a plain request was aborted there, on any line: the node kept nothing
            // (Tokens/ui/e2e/wallet-entry-latency.mjs, step 1).
            keepalive: true,
        });
        return reply.status === 204 || reply.ok;
    } catch {
        return false;
    }
};

const read = async (kind: Kind, app: string, how: "take" | "peek" | "own"): Promise<string | undefined> => {
    if (how !== "own" && !isAppName(app)) return undefined;
    if (how === "own") how = "take";
    try {
        const reply = await fetch(`/common/transit/${kind}/${app}/${how}`, { method: "POST", credentials: "same-origin", cache: "no-store" });
        if (reply.status !== 200) return undefined;
        const value = await reply.text();
        return value.length > 0 && value.length <= KIND_MAX[kind] && VALUE.test(value) ? value : undefined;
    } catch {
        return undefined;
    }
};

/** What was left under `kind` for `app`, once. */
export const takeFor = (kind: Kind, app: string) => read(kind, app, "take");
/**
 * FOR THE SUPERVISOR ITSELF: the guest login that the vault's page signs
 * with the passkey's guest key when an account is made (passkey/page.ts):
 * left by that page, and taken, once, by the vault's frame under the
 * supervisor's arriving frame (keystore.ts `ks/arrived`). It names no
 * account's session. The path is fixed here.
 */
export const putOwnLogin = (value: string): Promise<boolean> => putAt("login", OWN, value);
export const takeOwnLogin = (): Promise<string | undefined> => read("login", OWN, "own");

/** The one-time public key left for `app`, which stays where it is. */
export const peekOtk = (app: string) => read("otk", app, "peek");

// NOTHING IS ASKED FOR WHERE NOTHING CAN BE. The node says that a slot is empty with a 404, which a browser lists as a
// failed request. A sign-up that did not start at the app's own pages (a person's invite link) leaves no request for
// the app, so every question about it would end that way. Only the first is asked, because only the node knows the
// answer; what follows from it is not asked again.

/**
 * The request that waits for `app` (`peekOtk`), with its clearing for when the account exists: a request to the node
 * only where one was found.
 */
export const waitingOtk = async (app: string): Promise<{ request: string | undefined; clear: () => Promise<void> }> => {
    const request = await peekOtk(app);
    return { request, clear: async () => void (request === undefined ? undefined : await takeFor("otk", app)) };
};

/**
 * Leaves the request of the vault's frame for `app` (`otk`) and WAITS until the node has it, at most `ms`. The page
 * above goes on to another host as soon as the frame answers it, and a browser drops a request of a frame that is
 * still on its way then. Where the visitor goes on to make an account (the node's sign-up service: nothing carries
 * the request in an address) the vault's page then found no request and made the app's pages no keys. Whether the
 * node has it.
 */
export const leaveOtk = (app: string, request: string, ms = 1500): Promise<boolean> =>
    Promise.race([putFor("otk", app, request), new Promise<boolean>((over) => setTimeout(() => over(false), ms))]);

/**
 * The sealed keys left for `app`, for the vault's frame under its pages: asked for only where that frame `holdsKey`,
 * the one-time key of a request it made. They are sealed to that key and are left only for a request, so a frame
 * that made none has nothing to take and could open nothing.
 */
export const keysFor = async (app: string, holdsKey: boolean): Promise<string | undefined> => (holdsKey ? takeFor("keys", app) : undefined);
