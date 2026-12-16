// THE ACCOUNT'S SIGN-IN TO THE APP, LEFT BY THE VAULT'S OWN PAGE on the way into the app (enter/page.ts).
//
// In a browser that keeps the vault's frame under the sign-in page apart from the vault's own storage, that frame
// may hold no key of an account whose key this page holds: the sign-in page cannot have the app's sign-in signed
// there. It says so in this page's address (`login=1`), and this page signs it, as the passkey page signs a new
// account's (login-tx.ts), and leaves it with the node for the app (transit.ts `login`, one per app, taken once).
// The vault's frame under the sign-in page takes it there (`takeLoginFor`: passkey/ops.ts `pk/login-for`).
//
// WHEN IT IS SIGNED: only when the address asks, this page has somewhere it accepts to go back to, and THE PERSON
// SAID SO: they chose this account for this app on the sign-in page a moment ago (the note, taken once), or they
// answered this page's own question. Nothing else is permission: not the address alone, and not that the app is of
// a group the vault trusts.
import { signedLoginAs } from "../keystore";
import { type Kind, putFor, takeFor } from "../transit";

const NAME = /^[a-z][a-z0-9-]{0,17}$/;

/** Where this page goes back to: Supervisor's sign-in page on this network, and nowhere else. `value`: the address's `return`. */
export const returnTo = (value: string | null, protocol: string, root: string): URL | undefined => {
    try {
        const url = new URL(value ?? "");
        return url.protocol === protocol && url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" ? url : undefined;
    } catch {
        return undefined;
    }
};

export interface LoginAsked {
    /** The address says `login=1`. */
    asked: boolean;
    /** This page has an address it accepts to go back to (`returnTo`). */
    back: boolean;
    /** The note that the person chose this account for this app, or had answered before their passkey: taken, and it stood. */
    noted: boolean;
    /** The person pressed this page's own question for this app and account, in this visit. */
    pressed: boolean;
}

/** Whether this visit signs the account's sign-in to the app. */
export const maySignLogin = (said: LoginAsked): boolean => said.asked && said.back && (said.noted || said.pressed);

export interface LoginWays {
    sign: (account: string, app: string) => Promise<string | undefined>;
    put: (kind: Kind, app: string, value: string) => Promise<boolean>;
}
const ways: LoginWays = { sign: signedLoginAs, put: putFor };

/**
 * Signs `account`'s sign-in to `app` and leaves it for THAT app, under the account's name. False where nothing was
 * left: no key is kept here that signs one, or the node did not keep it. The sign-in page then goes on as it does
 * where nothing waits.
 */
export const leaveLogin = async (account: string, app: string, by: LoginWays = ways): Promise<boolean> => {
    if (!NAME.test(account) || !NAME.test(app)) return false;
    const login = await by.sign(account, app);
    if (!login) return false;
    return by.put("login", app, `${account}.${login}`);
};

/**
 * What waits for `app`, TAKEN (it is gone from then on, whoever it was for): the sign-in, if it is `account`'s.
 * Nothing where none waited or it is another account's.
 */
export const takeLoginFor = async (app: string, account: string, take: (kind: Kind, app: string) => Promise<string | undefined> = takeFor): Promise<string | undefined> => {
    if (!NAME.test(account) || !NAME.test(app)) return undefined;
    const waiting = await take("login", app);
    const dot = waiting?.indexOf(".") ?? -1;
    if (!waiting || dot < 1 || waiting.slice(0, dot) !== account) return undefined;
    const login = waiting.slice(dot + 1);
    return login.length > 0 ? login : undefined;
};
