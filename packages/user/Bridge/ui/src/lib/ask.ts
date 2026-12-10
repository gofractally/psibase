// WHAT THE PAGE KEEPS ACROSS A VISIT TO ANOTHER APP, and the addresses it
// is brought back at.
//
// Where the wallet has to ask the person, on a page of its own host the
// plugin's call ends with the library's `needsUser` (DOCK-APPS.md section
// 5): the page shows the wallet's sentence and ONE button, which hands
// the need to `plugin.proceed`. The page reads no id and builds no
// address. In the dock the wallet's page is shown on top and the call
// simply waits. Back here the page asks its plugin again, the same.

/** The addresses such a visit arrives at: `/` (as they were given out while that was the whole bridge), Send and History. */
const ownPath = (pathname: string) => pathname === "/" || pathname === "/send" || pathname === "/history";

/** Where the wallet returns the person after a send's request is decided: the path the bridge's plugin gave it (`BACK_TO_SEND`). */
export const BACK_TO_SEND = "back=send";
/** Whether the page was opened at that return address. */
export const backToSend = (where: { pathname: string; search: string }): boolean =>
    where.pathname === "/" && new URLSearchParams(where.search).get("back") === "send";

/**
 * The token of a take the wallet returned the person from: the path the
 * bridge's plugin gave it (`back_to_take`: `/?back=take-<token>`). Null:
 * the page was not opened at such an address.
 */
export const backToTake = (where: { pathname: string; search: string }): number | null => {
    const found = /^take-([0-9]{1,10})$/.exec(new URLSearchParams(where.search).get("back") ?? "");
    return ownPath(where.pathname) && found ? Number(found[1]) : null;
};

/**
 * WHAT ANOTHER APP'S LINK HANDS THE FORM (the wallet's "send it with the
 * bridge"): `/?to=<name@network>&token=<number or symbol>&amount=<amount>`.
 * It only fills the form; nothing is sent without the person's press.
 * Null: the address carries none of it.
 */
export const handedOver = (where: { pathname: string; search: string }): { to: string; token: string; amount: string } | null => {
    const asked = new URLSearchParams(where.search);
    if (!ownPath(where.pathname) || asked.has("back")) return null;
    const short = (name: string, most: number) => (asked.get(name) ?? "").trim().slice(0, most);
    const [to, token, amount] = [short("to", 300), short("token", 32), short("amount", 40)];
    return to || token || amount ? { to, token, amount } : null;
};

// ---- the draft: what the person had entered, kept across the visit ----

/** What was being sent (`provider`: where its chain was checked). `again`: it was already tried by itself once after a return. */
export type Draft = { token: string; amount: string; chain: string; provider: string; receiver: string; days: string; from: { trustee: string; kind: number; tag: string }; /** The token as it was shown ("PSI"), for what is said after the send. */ label: string; again?: boolean };

const draftKey = (user: string) => `bridge:send-draft:${user}`;
type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** Keeps the form for this account, in this tab. */
export const keepDraft = (user: string, draft: Draft, kept: Kept = window.sessionStorage): void => {
    try {
        kept.setItem(draftKey(user), JSON.stringify(draft));
    } catch {
        // (No storage: the person types it again.)
    }
};

/** The form kept for this account, once: it is removed as it is read. */
export const takeDraft = (user: string, kept: Kept = window.sessionStorage): Draft | null => {
    try {
        const text = kept.getItem(draftKey(user));
        kept.removeItem(draftKey(user));
        if (!text) return null;
        const read = JSON.parse(text) as Record<string, unknown>;
        const of = (name: string) => (typeof read[name] === "string" ? (read[name] as string) : "");
        // (Where it is paid from: what is not such a place is the person's own balance.)
        const place = (typeof read.from === "object" && read.from !== null ? read.from : {}) as Record<string, unknown>;
        const from = { trustee: typeof place.trustee === "string" ? place.trustee : "", kind: typeof place.kind === "number" ? place.kind : 0, tag: typeof place.tag === "string" ? place.tag : "" };
        return { token: of("token"), amount: of("amount"), chain: of("chain"), provider: of("provider"), receiver: of("receiver"), days: of("days"), from, label: of("label"), again: read.again === true };
    } catch {
        return null;
    }
};
