import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// APPS THE VISITOR LOGGED OUT OF WHERE THE SIGN-IN PAGES' RECORDS COULD NOT
// BE WRITTEN (gofractally/psibase#2390). An app's own "Log out" is done by
// the supervisor's frame under the app's page (host/sign-out.ts), with no
// visit to the sign-in page. In a browser that keeps a framed origin's
// storage apart under each top-level page, that frame cannot write the
// sign-in pages' record that the visitor left the app (sign-in/device.ts
// `rememberChoice`), and the next visit to the app would be entered again
// by itself. A cookie of this host is seen by both: the frame notes the
// app here, and the sign-in pages take it up into their own records when
// one of them is next opened (`takeLeft`), before they decide anything.
//
// WHAT IS NOTED: app names. Nothing secret. Only a script of this origin
// writes the cookie (`__Host-`, SameSite=Strict): it is the supervisor's
// own mark, never an address's or an app's word. Taking it up only ever
// logs an app OUT in the sign-in pages' records.
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-LEFT" : "LEFT";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
const APP = appNamePattern;
const MOST = 16;
const KEPT_SECONDS = 30 * 24 * 3600;

/** The names a cookie's value lists: each once, only names. */
export const namesIn = (value: string | undefined): string[] => {
    const names: string[] = [];
    for (const each of (value ?? "").split(".")) if (APP.test(each) && !names.includes(each)) names.push(each);
    return names.slice(-MOST);
};

const read = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${NAME}=`))
                ?.slice(NAME.length + 1),
        );
    } catch {
        return [];
    }
};

const write = (apps: string[]) => {
    try {
        document.cookie = `${NAME}=${apps.join(".")}; ${attributes}; Max-Age=${apps.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the sign-in pages do not hear of it.
    }
};

/** For the frame under an app's page: the visitor logged out of `app`. */
export const noteLeft = (app: string): void => {
    if (!APP.test(app)) return;
    write(namesIn([...read().filter((each) => each !== app), app].join(".")));
};

/** For a sign-in page, as it starts: the apps that were noted, once. The cookie is removed. */
export const takeLeft = (): string[] => {
    const apps = read();
    if (apps.length) write([]);
    return apps;
};

// ACCOUNTS THAT SIGNED OUT OF THE DOCK where the sign-in pages' record could not be written: the same, for the
// account's own mark there (sign-in/device.ts `signedOut`: the account is listed, and its passkey is what gets back
// in). Account names, which are nothing secret; taking them up only ever makes the sign-in pages ask for a passkey.
const OUT = secure ? "__Host-OUT" : "OUT";

const readOut = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${OUT}=`))
                ?.slice(OUT.length + 1),
        );
    } catch {
        return [];
    }
};

const writeOut = (accounts: string[]) => {
    try {
        document.cookie = `${OUT}=${accounts.join(".")}; ${attributes}; Max-Age=${accounts.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the sign-in pages do not hear of it.
    }
};

/** For the frame under the dock's page: `account` signed out of the dock. */
export const noteSignedOut = (account: string): void => {
    // (`namesIn` keeps only names: anything else given here is not written.)
    writeOut(namesIn([...readOut().filter((each) => each !== account), account].join(".")));
};

/** For a sign-in page, as it starts: the accounts that were noted, once. The cookie is removed. */
export const takeSignedOut = (): string[] => {
    const accounts = readOut();
    if (accounts.length) writeOut([]);
    return accounts;
};
