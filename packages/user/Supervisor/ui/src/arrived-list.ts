// ACCOUNTS THAT ARRIVED WITHOUT PASSING THE SIGN-IN PAGES (gofractally/
// psibase#2390). A sign-up ends on the vault's own page, which sends the
// visitor straight to the app: the supervisor's frame in the app's entering
// page (arrive.ts) is the first of this origin to hear of the account. In a
// browser that keeps a framed origin's storage apart under each top-level
// page, nothing that frame stores is seen by the sign-in pages. A cookie of
// this host is: the frame notes the account and the app here, and the
// sign-in pages take the notes up into their own record of this browser's
// accounts (sign-in/device.ts) the next time one of them is opened.
//
// What is noted is public and decides nothing by itself: an account's name
// and the app it was made on the way into. No token and no key. A page of
// this origin writes it; a name that is not this browser's would be listed
// with no key behind it, as any account whose key this browser lacks.
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-ARRIVED" : "ARRIVED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
const ONE = /^[a-z][a-z0-9-]{0,17}\.[a-z][a-z0-9-]{0,17}$/;
const MOST = 16;

export interface Arrival {
    app: string;
    account: string;
}

const read = (): Arrival[] => {
    try {
        const value = document.cookie
            .split(/;\s*/)
            .find((part) => part.startsWith(`${NAME}=`))
            ?.slice(NAME.length + 1);
        return (value ?? "")
            .split("_")
            .filter((one) => ONE.test(one))
            .map((one) => ({ app: one.slice(0, one.indexOf(".")), account: one.slice(one.indexOf(".") + 1) }));
    } catch {
        return [];
    }
};

const write = (list: Arrival[]) => {
    try {
        const value = list.map((a) => `${a.app}.${a.account}`).join("_");
        document.cookie = `${NAME}=${value}; ${attributes}; Max-Age=${list.length ? 400 * 24 * 3600 : 0}`;
    } catch {
        // No cookies here: the sign-in pages ask who this is, and the passkey answers.
    }
};

/** For the arriving frame: `account` was made on the way into `app`, and is entered there. */
export const noteArrival = (app: string, account: string): void => {
    if (!ONE.test(`${app}.${account}`)) return;
    write([...read().filter((a) => !(a.app === app && a.account === account)), { app, account }].slice(-MOST));
};

/** For the sign-in pages: what was noted, once. */
export const takeArrivals = (): Arrival[] => {
    const list = read();
    if (list.length) write([]);
    return list;
};
