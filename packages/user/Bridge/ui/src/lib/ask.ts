// WHEN ANOTHER APP NEEDS THE PERSON: the one path of the page for it.
//
// The bridge's plugin asks the wallet's plugin for what is the wallet's (to
// move the person's tokens into a send; to read their balances). Where the
// wallet has no permission for the bridge it records the request and
// refuses `needs-user` with the request's id, and the bridge's plugin
// passes that failure up unchanged:
//
//   needs-user: tokens <id>: bridge asks to move 10.0000 PSI: that is yours to decide, in tokens
//
// The page then keeps what the person entered, shows the wallet's own
// sentence and ONE button. Pressed:
//   - AS THE TOP WINDOW it goes to the asked app's own approval page with
//     the id and nothing else that matters,
//       https://<app>.<network>/approve.html?request=<id>&user=<account>
//     (the Exchange's `approvalPage`, Exchange/ui/src/links.js). What that
//     page shows comes from the record its plugin kept, and it returns the
//     person to the path in that record (`/?back=send`).
//   - FRAMED (under the home page's dock) the page DOES NOT NAVIGATE: it
//     tells its host, which shows the asked app's interface on top and
//     takes it away again (`askHost`).
// Back here the page asks its plugin again, the same.
//
// (The project's "Asking another app for something": steps 3, 4, 6, 7.)

/** A failure's text: the message of an `Error`, or the value as text. */
const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error ?? ""));

/** What a `needs-user` failure names: the app that asks the person, the request's id there, and that app's own sentence. */
export type Need = { app: string; id: string; words: string };

/** The one app the bridge's plugin asks for what is the person's: the wallet. */
export const WALLET = "tokens";

/**
 * The need a failure names, or null for any other failure: also for a
 * `needs-user` that is not a recorded request of the wallet's (the vault's
 * "use your passkey" is one: it names no app and no id).
 */
export const needOf = (error: unknown): Need | null => {
    const found = /^needs-user: ([a-z][a-z0-9-]{0,17}) ([A-Za-z0-9_-]{1,128}): ([\s\S]*)$/.exec(messageOf(error));
    return found && found[1] === WALLET ? { app: found[1], id: found[2], words: found[3] } : null;
};

type Where = { protocol: string; host: string };
const networkOf = (where: Where) => where.host.split(".").slice(1).join(".");

/** The asked app's own approval page for a request, as the account it was made as. */
export const approvalPage = (need: Need, user: string, where: Where): string =>
    `${where.protocol}//${need.app}.${networkOf(where)}/approve.html?${new URLSearchParams({ request: need.id, user })}`;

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
    return where.pathname === "/" && found ? Number(found[1]) : null;
};

/**
 * WHAT ANOTHER APP'S LINK HANDS THE FORM (the wallet's "send it with the
 * bridge"): `/?to=<name@network>&token=<number or symbol>&amount=<amount>`.
 * It only fills the form; nothing is sent without the person's press.
 * Null: the address carries none of it.
 */
export const handedOver = (where: { pathname: string; search: string }): { to: string; token: string; amount: string } | null => {
    const asked = new URLSearchParams(where.search);
    if (where.pathname !== "/" || asked.has("back")) return null;
    const short = (name: string, most: number) => (asked.get(name) ?? "").trim().slice(0, most);
    const [to, token, amount] = [short("to", 300), short("token", 32), short("amount", 40)];
    return to || token || amount ? { to, token, amount } : null;
};

// ---- framed: the host shows the other app ----

/** The trusted page that frames apps (the home page with its dock). */
export const HOST_APP = "home";
/**
 * WHAT A FRAMED PAGE TELLS ITS HOST: "this app needs the person to decide
 * the request `request` in `app` (as `user`); show that app's interface,
 * then come back to me."
 *
 * NOTHING ANSWERS THIS YET. The dock experiment
 * (branch claude/home-dock-experiment, common-lib `dock.ts`, Home/ui/src/main.ts)
 * takes from a frame `{ dock: 1, type }` with the types hello, height,
 * route, open-app, open-link, account and session, posted to
 * `https://home.<network>`. The nearest, `open-app { app, path }`, SWITCHES
 * to the other app's whole page: it does not show it on top, carries no
 * request, and does not come back. So this is a message of the same shape
 * with a type of its own; a host that does not know it ignores it, and the
 * page says so to the person.
 */
export type NeedsPerson = { dock: 1; type: "needs-user"; app: string; request: string; user: string };
export const askHost = (need: Need, user: string, where: Where, post: (message: NeedsPerson, origin: string) => void): void =>
    post({ dock: 1, type: "needs-user", app: need.app, request: need.id, user }, `${where.protocol}//${HOST_APP}.${networkOf(where)}`);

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
