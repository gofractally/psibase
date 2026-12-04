// A VISIT THE SWITCHING PAGE SENDS ON TO THE SIGN-IN PAGE (switch.ts
// `toSignIn`), noted where only this origin can write: this tab's
// sessionStorage. The sign-in page sends an address that asks for a switch
// (`switch=<name>`) to the switching page, which asks the visitor
// (account.ts); a visit that comes FROM the switching page must not be
// sent back there, and one the visitor already said yes to there is not
// asked about a second time. An address cannot say either: an app's page
// writes addresses. Good once, for the app and account it names, for a
// few seconds.
const KEY = "psibase.switch.sent.v1";
const GOOD_MS = 30_000;

export const noteSent = (app: string, account: string, confirmed: boolean): void => {
    try {
        window.sessionStorage.setItem(KEY, JSON.stringify({ app, account, confirmed, at: Date.now() }));
    } catch {
        // Not noted: the sign-in page sends the visitor to the switching page once more, which asks.
    }
};

/** The note for this app and account, taken out: `confirmed` as the switching page left it. Nothing if there is none. */
export const takeSent = (app: string, account: string): { confirmed: boolean } | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(KEY) ?? "null") as { app?: unknown; account?: unknown; confirmed?: unknown; at?: unknown } | null;
        window.sessionStorage.removeItem(KEY);
        if (!kept || kept.app !== app || kept.account !== account || typeof kept.at !== "number" || Math.abs(Date.now() - kept.at) > GOOD_MS) return undefined;
        return { confirmed: kept.confirmed === true };
    } catch {
        return undefined;
    }
};

// THE SIGN-IN PAGE SENDING ITSELF TO LOG AN ACCOUNT IN AGAIN (`relogin=<name>` in its own address): noted here the
// same way, by the page that sends, because an address cannot say it. `relogin` written by anybody else (an app's
// page, another site) would have the visitor's passkey asked for and the app entered as an account they never chose
// for it; it is honoured only with this note, or where the app is entered as that account already. Good once, for
// the app and account it names, for a few seconds.
const RELOGIN_KEY = "psibase.sign-in.relogin.v1";

export const noteRelogin = (app: string, account: string): void => {
    try {
        window.sessionStorage.setItem(RELOGIN_KEY, JSON.stringify({ app, account, at: Date.now() }));
    } catch {
        // Not noted: the visit ends at the accounts, which ask.
    }
};

/** Whether this page left the note for this app and account a moment ago; it is taken out either way. */
export const takeRelogin = (app: string, account: string): boolean => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(RELOGIN_KEY) ?? "null") as { app?: unknown; account?: unknown; at?: unknown } | null;
        window.sessionStorage.removeItem(RELOGIN_KEY);
        return !!kept && kept.app === app && kept.account === account && typeof kept.at === "number" && Math.abs(Date.now() - kept.at) <= GOOD_MS;
    } catch {
        return false;
    }
};
