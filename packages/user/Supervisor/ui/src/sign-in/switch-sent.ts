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
