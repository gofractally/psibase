// ACCOUNTS THAT ARRIVED WITHOUT PASSING THE SIGN-IN PAGES (gofractally/
// psibase#2390). A sign-up ends on the vault's own page, which sends the
// visitor straight to the app: the supervisor's frame in the app's entering
// page (arrive.ts) is the first of this origin to hear of the account. In a
// browser that keeps a framed origin's storage apart under each top-level
// page, nothing that frame stores is seen by the sign-in pages. A cookie of
// this host is: the frame notes the arrival here, and the sign-in pages
// take it up into their own records the next time one of them is opened
// (`takeUpArrivals`, which the frame itself runs where its storage IS the
// sign-in pages').
//
// WHAT IS NOTED: the account, the app it was made on the way into, which
// passkey made it, and THE PASSKEY'S GUEST LOGIN that the vault's page
// signed for the supervisor, UNEXCHANGED: a public key, a time and one
// signature, good for two minutes, for a session that names no account (the
// same guest a sign-in page's passkey step logs in). A sign-in page that is
// opened in that time exchanges it (`settleArrivals`); after that it is
// worth nothing. (So the arriving frame sends the person round by one at
// once where its storage is kept apart: arrive.ts, gofractally/psibase#3413.)
// NO SESSION TOKEN IS EVER PUT IN THIS COOKIE: where the
// arriving frame's storage is the sign-in pages' own, the session it
// exchanged is kept where they keep theirs (`recordArrival`), and no cookie
// is written. The cookie is this host's only (`__Host-`, SameSite=Strict),
// lasts five minutes, and is removed when it is first taken up.
//
// WHICH NETWORK AN ARRIVAL IS OF. The sign-in pages keep, with their records,
// the chain those are about, and forget records that name another chain or
// none (sign-in/main.ts `forgetOtherNetwork`). An arrival is about the chain
// it was made on a moment ago, so a sign-in page does that forgetting BEFORE
// it takes an arrival up (`settleArrivals`' `first`): what it forgets is
// then never the arrival. Without that, a person whose first page of the
// network was an invite's link had their new account forgotten by the first
// sign-in page they came to, the one that was to give the app its keys.
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { forgetLeft } from "./left-list";
import { openedBy } from "./opened-by";
import { nodeOwn } from "./sign-in/node-own";
import { markSigned } from "./signed-mark";

const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-ARRIVED" : "ARRIVED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
/** The account that arrived is an account; the app it arrived at is an app (a letter first), as the arriving frame holds the two (arrive.ts). */
const ACCOUNT = accountNamePattern;
const APP = appNamePattern;
/**
 * AND NEVER ONE OF THE NODE'S OWN SERVICES (sign-in/node-own.ts; gofractally/psibase#3386): an arrival at one is not
 * noted, not taken up and not recorded, so the sign-in pages' record never says that one is entered as an account.
 */
const atApp = (app: unknown): boolean => typeof app === "string" && APP.test(app) && !nodeOwn(app);
const MOST = 3;
const DEVICE_KEY = "psibase.accounts.v1";
const SESSION_KEY = "psibase.guest-session.v1";
export interface Arrival {
    app: string;
    account: string;
    /** Base64url id of the passkey that made the account; "" if it was not said. */
    credentialId: string;
    /**
     * WHICH KIND OF ID THAT IS, as the vault said it with the id (Vault passkey/own-login.ts): true where the account
     * was made with its secret key typed in a passkey's place, and the id stands in for a passkey's. The account's
     * record is written with the kind (opened-by.ts), and no passkey of that id is ever asked for.
     */
    byKey?: boolean;
    /** The passkey's guest login for the supervisor, not exchanged. */
    proof?: GuestProof;
}

/** A guest login as the node takes it: the key (hex DER), when it ends (seconds), the signature (hex r || s). */
export interface GuestProof {
    key: string;
    exp: number;
    sig: string;
}

/** The guest's session, as the sign-in pages keep it (guest-session.ts). */
export interface OwnSession {
    token: string;
    guest: string;
    exp: number;
    publicKey: string;
}

/** Exchanges a guest login for the guest's session, at `address` (the transaction service's `/guest-login`). Nothing if it is not taken. */
export const redeem = async (address: string, proof: GuestProof): Promise<OwnSession | undefined> => {
    try {
        if (proof.exp <= Date.now() / 1000 + 2) return undefined;
        const reply = await fetch(address, { method: "POST", headers: { "Content-Type": "application/json", Accept: "application/json" }, body: JSON.stringify(proof) });
        const made = reply.ok ? ((await reply.json()) as { access_token?: unknown; guest?: unknown; exp?: unknown }) : {};
        if (typeof made.access_token !== "string" || !made.access_token || typeof made.guest !== "string" || typeof made.exp !== "number") return undefined;
        return { token: made.access_token, guest: made.guest, exp: made.exp, publicKey: proof.key };
    } catch {
        return undefined;
    }
};

const b64 = (text: string) => btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const unb64 = (value: string) => atob(value.replace(/-/g, "+").replace(/_/g, "/"));

const read = (): Arrival[] => {
    try {
        const value = document.cookie
            .split(/;\s*/)
            .find((part) => part.startsWith(`${NAME}=`))
            ?.slice(NAME.length + 1);
        if (!value) return [];
        const list = JSON.parse(unb64(value)) as Arrival[];
        return Array.isArray(list)
            ? list.filter(
                  (a) =>
                      a &&
                      atApp(a.app) &&
                      ACCOUNT.test(a.account) &&
                      typeof a.credentialId === "string" &&
                      /^[A-Za-z0-9_-]{0,200}$/.test(a.credentialId) &&
                      // (The kind of the id: said as true or false, or not said at all. Anything else is no note of ours.)
                      (a.byKey === undefined || typeof a.byKey === "boolean"),
              )
            : [];
    } catch {
        return [];
    }
};

const write = (list: Arrival[]) => {
    try {
        document.cookie = `${NAME}=${list.length ? b64(JSON.stringify(list)) : ""}; ${attributes}; Max-Age=${list.length ? 300 : 0}`;
    } catch {
        // No cookies here: the sign-in pages ask who this is, and the passkey answers.
    }
};

/** For the arriving frame: `arrival.account` was made on the way into `arrival.app`, and is entered there. */
export const noteArrival = (arrival: Arrival): void => {
    if (!atApp(arrival.app) || !ACCOUNT.test(arrival.account)) return;
    write([...read().filter((a) => !(a.app === arrival.app && a.account === arrival.account)), arrival].slice(-MOST));
};

/** The accounts become the sign-in pages' own: listed with their passkey, chosen for their app, the last one current; and the guest's `session`, where the pages hold none that is still good. */
const record = (arrived: Arrival[], session?: OwnSession): void => {
    const device = JSON.parse(window.localStorage.getItem(DEVICE_KEY) ?? "{}") as {
        accounts?: { name: string; credentialId?: string }[];
        apps?: Record<string, string>;
        current?: string;
        pendingName?: string;
        pendingMade?: string;
    };
    let accounts = Array.isArray(device.accounts) ? device.accounts : [];
    const apps = { ...device.apps };
    let current = device.current;
    for (const a of arrived) {
        // (A new account's keys are the first of each kind.)
        // (What opened it, and which kind of id that is: written by the one writer of the two. opened-by.ts.)
        const entry = openedBy({ name: a.account, ownerSeq: "0", activeSeq: "0", held: true }, a.credentialId, a.byKey === true);
        accounts = [...accounts.filter((each) => each.name !== a.account), entry];
        apps[a.app] = a.account;
        current = a.account;
        if (device.pendingName === a.account) {
            delete device.pendingName;
            delete device.pendingMade;
        }
    }
    window.localStorage.setItem(DEVICE_KEY, JSON.stringify({ ...device, accounts, apps, current }));
    // (Which passkey this browser last used: the sign-in page asks for that one. sign-in/main.ts `HAS_PASSKEY_KEY`.)
    // (A PASSKEY: where the last arrival was made with its secret key typed, its id stands in for one and is not
    // noted as "this browser's passkey": no device has a passkey of that id to be asked for.)
    const last = [...arrived].reverse().find((a) => a.credentialId);
    const passkey = last?.credentialId;
    if (passkey && last.byKey !== true) window.localStorage.setItem("psibase.has-passkey.v1", passkey);
    if (session) {
        const held = JSON.parse(window.localStorage.getItem(SESSION_KEY) ?? "null") as { exp?: number } | null;
        if (!held || typeof held.exp !== "number" || held.exp <= Date.now() / 1000 + 60)
            window.localStorage.setItem(SESSION_KEY, JSON.stringify({ ...session, credentialId: passkey ?? "" }));
    }
    markSigned(true);
};

/** For the arriving frame WHERE ITS STORAGE IS THE SIGN-IN PAGES' OWN: recorded at once, with the session it exchanged. No cookie. */
export const recordArrival = (arrival: Arrival, session?: OwnSession): void => {
    if (!atApp(arrival.app)) return;
    try {
        record([arrival], session);
    } catch {
        // No storage: the passkey says who this is.
    }
};

/**
 * For a sign-in page, in passing (its record of accounts is read in many
 * places): what was noted WITH NO SIGN-IN STILL TO EXCHANGE is taken up.
 * An arrival whose sign-in may still be good is left for `settleArrivals`.
 */
/**
 * WHAT THE ARRIVING FRAME KEEPS OF AN ARRIVAL (arrive.ts), by where its storage is:
 *   - NOT KEPT APART (its storage is the sign-in pages'): recorded at once, with the guest's session.
 *   - KEPT APART under the app's page: NOTED in the cookie for the sign-in pages, the guest login unexchanged; and
 *     nothing that says which accounts the browser has is kept there. BUT UNDER THE DOCK'S PAGE (`dock`) the account
 *     is ALSO recorded in this frame's own storage, as the sign-in pages would record it (the same `record`, so the
 *     same entry, and one row for an account however often it is written): the accounts screen the dock frames
 *     ("Account & keys") reads its list there, and the dock is where the person is known. THE NOTE IS LEFT for a
 *     sign-in page that is a page of its own to settle as before; where that page's storage turns out to be this
 *     same one, it writes the same entry again.
 *
 * AND THE NOTE THAT THE APP WAS LEFT IS DROPPED (left-list.ts `forgetLeft`; gofractally/psibase#3409), wherever the
 * frame's storage is. That note stands until the app's session was ended, which may be a later sign-in page's doing,
 * and the arrival's session is newer than it: the page that settles the arrival would then take the app up, leave it
 * in its record and end the session the arrival was given. (The other way round is `forgetArrival`: a "Log out"
 * after the arrival drops the arrival's note, and its own note of the app stands.) HERE, AND NOT WHERE A SIGN-IN PAGE
 * SETTLES THE ARRIVAL, because nothing but what the vault's own page left reaches this function: the frame is handed
 * the account and its sign-in by the vault's frame alone, the node took that sign-in, and the app's host has the
 * session (arrive.ts `finish`). The page above the frame can ask for that and can supply none of it.
 */
export const keepArrival = (arrival: Arrival, apart: boolean, dock: boolean, guest?: OwnSession): void => {
    if (atApp(arrival.app)) forgetLeft(arrival.app);
    const { app, account, credentialId } = arrival;
    // (The kind of the id goes wherever the id goes.)
    const kind = arrival.byKey === undefined ? {} : { byKey: arrival.byKey };
    if (!apart) return recordArrival({ app, account, credentialId, ...kind }, guest);
    noteArrival(arrival);
    if (dock) recordArrival({ app, account, credentialId, ...kind });
};

/**
 * THE PERSON SIGNED OUT OF THE BROWSER: no note of an arrival is left. One left behind would be taken up by the
 * next sign-in page as an account that has just arrived, and the account would be listed again.
 */
export const forgetArrivals = (): void => write([]);

/**
 * THE PERSON LEFT `app` WHERE THEY ARE (host/sign-out.ts), and, from the dock, signed out as `account`: no note of
 * an arrival at that app is left, nor one of that account anywhere. A note outlives the sign-up by minutes; taken up
 * after the sign-out, it would list the account as one that has just arrived and enter the app as it with no
 * sign-in, as if nobody had signed out. Notes of other accounts at other apps stay.
 */
export const forgetArrival = (app: string, account?: string): void => {
    const noted = read();
    const kept = noted.filter((a) => a.app !== app && (account === undefined || a.account !== account));
    if (kept.length !== noted.length) write(kept);
};

export const takeUpArrivals = (): void => {
    const arrived = read();
    const waiting = arrived.filter((a) => a.proof && a.proof.exp > Date.now() / 1000);
    const done = arrived.filter((a) => !waiting.includes(a));
    if (!done.length) return;
    try {
        record(done);
        write(waiting);
    } catch {
        // No storage: nothing is taken up.
    }
};

/**
 * For a sign-in page, as it starts: everything that was noted is taken up,
 * and the last arrival's guest login, if it may still be good, is exchanged
 * for the guest's session HERE, by the page that will keep it; what was
 * taken up is answered. `address`:
 * this network's guest-login address. The cookie is removed first: whatever
 * comes of the exchange, nothing is left in it. `first`: where the page
 * forgets records of another network, that, done before an arrival is
 * recorded (what it forgets must not be the arrival) and only where one
 * waits.
 */
export const settleArrivals = async (address: string, first?: () => Promise<void>): Promise<Arrival[]> => {
    const arrived = read();
    if (!arrived.length) return [];
    write([]);
    await first?.().catch(() => undefined);
    const last = [...arrived].reverse().find((a) => a.proof);
    const session = last?.proof ? await redeem(address, last.proof) : undefined;
    try {
        record(arrived, session);
    } catch {
        // No storage: nothing is taken up.
        return [];
    }
    return arrived;
};

/**
 * Whether `account` arrived at `app` among `settled` (what `settleArrivals` answered on this load): the arriving frame
 * set that host's session as the account a moment ago, so a sign-in page that is asked to enter the app as that very
 * account has no sign-in to make for it, and asks for no key and no passkey: it only has the app's pages given their
 * keys (the vault's own page, which made the account and holds them). AND THAT LOAD'S ROUND, where it came with the
 * vault's request, leaves the vault the sign-in page's note (sign-in/quiet-entry.ts rule 6; gofractally/psibase#3413):
 * the vault's own page then gives again, unasked, the grant it made at the sign-up. Only that load's: what was noted is
 * emptied as it is taken up, so the next load is answered nothing here.
 */
export const arrivedAt = (settled: Arrival[], app: string, account: string): boolean => settled.some((a) => a.app === app && a.account === account);
