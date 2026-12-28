// WHAT THE VAULT'S PAGE WAS DOING WHEN IT SENT THE VISITOR TO USE THEIR
// PASSKEY (page.ts `hereWith`), noted where only this origin writes: this
// tab's sessionStorage. The page comes back with `go=<what>` in its address
// and carries on; but an address is anybody's to write, and a page of any
// site could send a visitor to the passkey's page with a way back that
// says `go=destroy`. So `go` is honoured only with this note, which the
// page leaves when the VISITOR pressed for the thing, for the same account
// and the same request, once, within ten minutes.
//
// AND THE USE OF THE PASSKEY IS TAKEN FOR THAT ONE THING ONLY ON THE SAME NOTE (`takeAsked`). The passkey page's
// address says `fresh=1` where the page asks for the passkey to be used anew (page.ts `toPasskey`), and an address
// says it for nobody by itself: the passkey page leaves the proof that the passkey was just used (store.ts `proved`)
// only where this note says the vault's own page asked, for the account the passkey page is opened for and for the
// very address the visitor goes back to. Once.
const KEY = "psibase-vault.go.v1";
const GOOD_MS = 10 * 60 * 1000;

export interface Went {
    go: string;
    account: string;
    ticket: string;
    at: number;
    /**
     * THE PASSKEY IS ASKED FOR, TO BE USED ANEW FOR THIS ONE THING: the page's own address the visitor comes back to
     * with it (page.ts `hereWith`). It is in the note until the passkey page has read it (`takeAsked`), and not after.
     */
    back?: string;
}

export const noteGo = (storage: Pick<Storage, "setItem">, go: string, account: string, ticket: string, back: string, now = Date.now()): void => {
    try {
        storage.setItem(KEY, JSON.stringify({ go, account, ticket, at: now, back } satisfies Went));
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

/**
 * WHETHER THE VAULT'S OWN PAGE ASKED FOR THE PASSKEY TO BE USED ANEW, for `account` and to come back to `back`, within
 * the note's ten minutes. Asked by the passkey page before it leaves the proof (passkey/page.ts `openVault`).
 *
 * ASKED ONCE: the asking is taken out of the note either way, whatever is answered, and the rest of the note stays
 * for the page that left it, which carries on by it (`takeGo`). WHERE THE TAB DOES NOT TAKE THE NOTE BACK, NOTHING WAS
 * ASKED: an asking that could be read a second time is not one. No note, or what is kept is not one: not asked.
 */
export const takeAsked = (storage: Pick<Storage, "getItem" | "setItem">, account: string, back: string, now = Date.now()): boolean => {
    try {
        const { back: asked, ...rest } = JSON.parse(storage.getItem(KEY) ?? "null") as Partial<Went>;
        storage.setItem(KEY, JSON.stringify(rest));
        return asked === back && rest.account === account && typeof rest.at === "number" && now - rest.at >= 0 && now - rest.at <= GOOD_MS;
    } catch {
        return false;
    }
};
