// THE VISITOR ANSWERED THIS PAGE'S QUESTION, OR CHOSE ON THE SIGN-IN PAGE,
// BEFORE BEING SENT TO THEIR PASSKEY (enter/page.ts; gofractally/
// psibase#2390). The vault's page on the way into an app asks before it
// has a passkey used: its address is anybody's to write, and the passkey's
// dialog would otherwise be the first thing a visitor sent here saw. Once
// they have said yes (or the sign-in page noted their choice, which this
// page took), they go to the passkey's page and come back to this one,
// loaded anew: this note, in this tab's sessionStorage where only this
// origin writes, says the question is behind them. For the same app and
// account, once, within ten minutes.
const KEY = "psibase-vault.grant-answered.v1";
const GOOD_MS = 10 * 60 * 1000;

export const noteAnswered = (storage: Pick<Storage, "setItem">, app: string, account: string, now = Date.now()): void => {
    try {
        storage.setItem(KEY, JSON.stringify({ app, account, at: now }));
    } catch {
        // Not noted: the page asks again when the visitor is back.
    }
};

/** Whether this page left the note for this app and account; it is taken out either way. */
export const takeAnswered = (storage: Pick<Storage, "getItem" | "removeItem">, app: string, account: string, now = Date.now()): boolean => {
    try {
        const kept = JSON.parse(storage.getItem(KEY) ?? "null") as { app?: unknown; account?: unknown; at?: unknown } | null;
        storage.removeItem(KEY);
        return !!kept && kept.app === app && kept.account === account && typeof kept.at === "number" && now - kept.at >= 0 && now - kept.at <= GOOD_MS;
    } catch {
        return false;
    }
};
