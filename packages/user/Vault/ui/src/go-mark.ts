// WHAT THE VAULT'S PAGE WAS DOING WHEN IT SENT THE VISITOR TO USE THEIR
// PASSKEY (page.ts `hereWith`), noted where only this origin writes: this
// tab's sessionStorage. The page comes back with `go=<what>` in its address
// and carries on; but an address is anybody's to write, and a page of any
// site could send a visitor to the passkey's page with a way back that
// says `go=destroy`. So `go` is honoured only with this note, which the
// page leaves when the VISITOR pressed for the thing, for the same account
// and the same request, once, within ten minutes.
const KEY = "psibase-vault.go.v1";
const GOOD_MS = 10 * 60 * 1000;

export interface Went {
    go: string;
    account: string;
    ticket: string;
    at: number;
}

export const noteGo = (storage: Pick<Storage, "setItem">, go: string, account: string, ticket: string, now = Date.now()): void => {
    try {
        storage.setItem(KEY, JSON.stringify({ go, account, ticket, at: now } satisfies Went));
    } catch {
        // Not noted: the page comes back and waits for the visitor's press.
    }
};

/** Whether this page left the note for this very thing; it is taken out either way. */
export const takeGo = (storage: Pick<Storage, "getItem" | "removeItem">, go: string, account: string, ticket: string, now = Date.now()): boolean => {
    try {
        const kept = JSON.parse(storage.getItem(KEY) ?? "null") as Partial<Went> | null;
        storage.removeItem(KEY);
        return !!kept && kept.go === go && kept.account === account && kept.ticket === ticket && typeof kept.at === "number" && now - kept.at >= 0 && now - kept.at <= GOOD_MS;
    } catch {
        return false;
    }
};
