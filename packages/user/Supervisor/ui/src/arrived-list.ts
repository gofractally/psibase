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
// passkey made it, and THE SIGN-IN TO THE SUPERVISOR ITSELF that the vault's
// page signed beside the app's, UNEXCHANGED: it is good once, for five
// minutes from its signing, and for nothing but a session of this origin's
// own. A sign-in page that is opened in that time exchanges it
// (`settleArrivals`); after that it is worth nothing. NO SESSION TOKEN IS
// EVER PUT IN THIS COOKIE: where the arriving frame's storage is the
// sign-in pages' own it exchanges the sign-in itself and keeps the session
// where they keep theirs (`recordArrival`), and writes no cookie at all.
// The cookie is this host's only (`__Host-`, SameSite=Strict), lasts five
// minutes, and is removed when it is first taken up.
import { markSigned } from "./signed-mark";

const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-ARRIVED" : "ARRIVED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
const MOST = 3;
const DEVICE_KEY = "psibase.accounts.v1";
const SESSION_KEY = "psibase.guest-session.v1";

export interface Arrival {
    app: string;
    account: string;
    /** Base64url id of the passkey that made the account; "" if it was not said. */
    credentialId: string;
    /** The account's signed sign-in to the supervisor itself (packed, base64url), not exchanged; and until when it may still be good (ms). */
    login?: string;
    until?: number;
}

/** A session of this origin's own, as the sign-in pages keep one (guest-session.ts). */
export interface OwnSession {
    token: string;
    exp: number;
}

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
            ? list.filter((a) => a && ACCOUNT.test(a.app) && ACCOUNT.test(a.account) && typeof a.credentialId === "string" && /^[A-Za-z0-9_-]{0,200}$/.test(a.credentialId))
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
    if (!ACCOUNT.test(arrival.app) || !ACCOUNT.test(arrival.account)) return;
    write([...read().filter((a) => !(a.app === arrival.app && a.account === arrival.account)), arrival].slice(-MOST));
};

/** The accounts become the sign-in pages' own: listed with their passkey, chosen for their app, the last one current; and `session`, where the pages hold none that is still good. */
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
        const entry = { name: a.account, ownerSeq: "0", activeSeq: "0", held: true, ...(a.credentialId ? { credentialId: a.credentialId } : {}) };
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
    const passkey = [...arrived].reverse().find((a) => a.credentialId)?.credentialId;
    if (passkey) window.localStorage.setItem("psibase.has-passkey.v1", passkey);
    if (session) {
        const held = JSON.parse(window.localStorage.getItem(SESSION_KEY) ?? "null") as { exp?: number } | null;
        if (!held || typeof held.exp !== "number" || held.exp <= Date.now() / 1000 + 60)
            window.localStorage.setItem(SESSION_KEY, JSON.stringify({ token: session.token, guest: "", exp: session.exp, publicKey: "", credentialId: passkey ?? "" }));
    }
    markSigned(true);
};

/** For the arriving frame WHERE ITS STORAGE IS THE SIGN-IN PAGES' OWN: recorded at once, with the session it exchanged. No cookie. */
export const recordArrival = (arrival: Arrival, session?: OwnSession): void => {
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
export const takeUpArrivals = (): void => {
    const arrived = read();
    const waiting = arrived.filter((a) => a.login && (a.until ?? 0) > Date.now());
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
 * and the last arrival's sign-in to the supervisor, if it may still be
 * good, is exchanged for this origin's session HERE, by the page that will
 * keep it. `login`: this network's sign-in address. The cookie is removed
 * first: whatever comes of the exchange, the sign-in is not left in it.
 */
export const settleArrivals = async (login: string): Promise<void> => {
    const arrived = read();
    if (!arrived.length) return;
    write([]);
    let session: OwnSession | undefined;
    const last = [...arrived].reverse().find((a) => a.login && (a.until ?? 0) > Date.now());
    if (last?.login) {
        try {
            const b64 = last.login.replace(/-/g, "+").replace(/_/g, "/");
            const packed = Uint8Array.from(atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4)), (c) => c.charCodeAt(0));
            const reply = await fetch(login, { method: "POST", headers: { "Content-Type": "application/octet-stream", Accept: "application/json" }, body: new Blob([packed.buffer as ArrayBuffer]) });
            const made = reply.ok ? ((await reply.json()) as { access_token?: unknown }) : {};
            if (typeof made.access_token === "string" && made.access_token) session = { token: made.access_token, exp: Math.floor(Date.now() / 1000) + 30 * 24 * 3600 - 60 };
        } catch {
            // Not exchanged: the pages have no session, and the passkey makes one.
        }
    }
    try {
        record(arrived, session);
    } catch {
        // No storage: nothing is taken up.
    }
};
