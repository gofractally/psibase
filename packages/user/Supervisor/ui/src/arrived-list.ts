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
// passkey made it, and THE SUPERVISOR'S OWN SESSION for the account: the
// vault's page signed a sign-in to the supervisor itself beside the app's,
// and the arriving frame exchanged it. That session is this origin's, as
// what the sign-in pages keep in their storage is; it is never an app's
// (each sign-in is for one service). The cookie is this host's only
// (`__Host-`, SameSite=Strict), is written and read by this origin's
// script, and is cleared when taken up.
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
    /** The supervisor's own session for the account, and when it ends (seconds); absent if none was made. */
    token?: string;
    exp?: number;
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
        document.cookie = `${NAME}=${list.length ? b64(JSON.stringify(list)) : ""}; ${attributes}; Max-Age=${list.length ? 30 * 24 * 3600 : 0}`;
    } catch {
        // No cookies here: the sign-in pages ask who this is, and the passkey answers.
    }
};

/** For the arriving frame: `arrival.account` was made on the way into `arrival.app`, and is entered there. */
export const noteArrival = (arrival: Arrival): void => {
    if (!ACCOUNT.test(arrival.app) || !ACCOUNT.test(arrival.account)) return;
    write([...read().filter((a) => !(a.app === arrival.app && a.account === arrival.account)), arrival].slice(-MOST));
};

/**
 * What was noted becomes the sign-in pages' own, once: each account is
 * listed as this browser's with its passkey, chosen for its app and made
 * the current one, as a sign-up on these pages left it; and the session the
 * pages act under is the last arrival's, where they hold none that is still
 * good. ONLY WHERE THIS STORAGE IS THE SIGN-IN PAGES': a sign-in page calls
 * it, and the arriving frame does where it is not kept apart.
 */
export const takeUpArrivals = (): void => {
    const arrived = read();
    if (!arrived.length) return;
    try {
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
        const last = [...arrived].reverse().find((a) => a.token && typeof a.exp === "number");
        if (last) {
            const held = JSON.parse(window.localStorage.getItem(SESSION_KEY) ?? "null") as { exp?: number } | null;
            if (!held || typeof held.exp !== "number" || held.exp <= Date.now() / 1000 + 60)
                window.localStorage.setItem(SESSION_KEY, JSON.stringify({ token: last.token, guest: "", exp: last.exp, publicKey: "", credentialId: last.credentialId }));
        }
        // (Which passkey this browser last used: the sign-in page asks for that one. sign-in/main.ts `HAS_PASSKEY_KEY`.)
        const passkey = [...arrived].reverse().find((a) => a.credentialId)?.credentialId;
        if (passkey) window.localStorage.setItem("psibase.has-passkey.v1", passkey);
        markSigned(true);
        write([]);
    } catch {
        // No storage: nothing is taken up, and the passkey says who this is.
    }
};
