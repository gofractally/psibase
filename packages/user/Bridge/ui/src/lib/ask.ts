// WHAT THE PAGE KEEPS ACROSS A VISIT TO ANOTHER APP, and the addresses it
// is brought back at.
//
// Where the wallet has to ask the person, in Home (where this page runs)
// the wallet's page is shown on top and the call simply waits. A call
// that ends with the library's `needsUser` all the same is shown as the
// wallet's own sentence, with no button: the page hands nothing to the
// library and goes nowhere. What is kept here is for the addresses the
// bridge's plugin gives the wallet to bring a person back at: opened
// there, the page asks its plugin again, the same.

import { MAX_ACCOUNT_NAME_LENGTH, MAX_SUBACCOUNT } from "@shared/lib/schemas/account";

import { OWN_BALANCE, type PaidFrom, tagOf } from "./plugin";

/**
 * THE LONGEST LABEL A TOKEN CAN HAVE, and so the longest text that can name
 * one, in characters (the plugin's `tokens_core::name::MAX_LABEL`): an
 * account's name (10), a sub-account's suffix ("+255": 4), the dot, and a
 * token's name (18): 33. Text longer than this names no token: it is
 * refused, never cut.
 */
export const MAX_TOKEN_NAME_LENGTH = 18;
export const MAX_TOKEN_LABEL_LENGTH = MAX_ACCOUNT_NAME_LENGTH + `+${MAX_SUBACCOUNT}`.length + 1 + MAX_TOKEN_NAME_LENGTH;

/** The addresses such a visit arrives at: `/` (as they were given out while that was the whole bridge), Send and History. */
const ownPath = (pathname: string) => pathname === "/" || pathname === "/send" || pathname === "/history";

/** Where the wallet returns the person after a send's request is decided: the path the bridge's plugin gave it (`BACK_TO_SEND`). */
export const BACK_TO_SEND = "back=send";
/** Whether the page was opened at that return address. */
export const backToSend = (where: { pathname: string; search: string }): boolean =>
    where.pathname === "/" && new URLSearchParams(where.search).get("back") === "send";

/**
 * Whether the page was opened where the wallet returns the person after a
 * take's question (the path the bridge's plugin gave it: `/?back=take-…`).
 * THE ADDRESS NAMES NOTHING: what it says after `take-` is not read. Which
 * take is finished is what the page kept when the person pressed
 * (`keepTake`), or nothing is.
 */
export const backToTake = (where: { pathname: string; search: string }): boolean =>
    ownPath(where.pathname) && /^take-[0-9]{1,10}$/.test(new URLSearchParams(where.search).get("back") ?? "");

/**
 * HOW LONG WHAT WAS KEPT FOR A VISIT TO THE WALLET MAY BE FINISHED BY
 * ITSELF on the return. Older than this, a kept take is dropped, and a
 * kept send only fills the form: the person presses again.
 */
export const KEPT_FOR_MS = 10 * 60 * 1000;

/**
 * WHAT ANOTHER APP'S LINK HANDS THE FORM (the wallet's "send it with the
 * bridge"): `/?to=<name@network>&token=<number or name>&amount=<amount>`.
 * It only fills the form; nothing is sent without the person's press.
 * A token's text longer than any label (`MAX_TOKEN_LABEL_LENGTH`) is NOT
 * CUT (a label cut short can be another token's): the link then names no
 * token. Null: the address carries none of it.
 */
export const handedOver = (where: { pathname: string; search: string }): { to: string; token: string; amount: string } | null => {
    const asked = new URLSearchParams(where.search);
    if (!ownPath(where.pathname) || asked.has("back")) return null;
    const short = (name: string, most: number) => (asked.get(name) ?? "").trim().slice(0, most);
    const named = (asked.get("token") ?? "").trim();
    const [to, token, amount] = [short("to", 300), named.length <= MAX_TOKEN_LABEL_LENGTH ? named : "", short("amount", 40)];
    return to || token || amount ? { to, token, amount } : null;
};

// ---- the draft: what the person had entered, kept across the visit ----

/** What was being sent (`provider`: where its chain was checked). `again`: it was already tried by itself once after a return. */
export type Draft = { /** The token as it was typed or chosen: what the form is filled with again. */ token: string; /** THE TOKEN THE PERSON CONFIRMED, by its number (the plugin's reading of `token`, `Preview.token`): what is sent. */ id: number; amount: string; chain: string; provider: string; receiver: string; days: string; from: PaidFrom; /** That token's own label ("bridge.open-gold"), as it was shown to confirm and is said after the send. */ label: string; again?: boolean };

const draftKey = (user: string) => `bridge:send-draft:${user}`;
const takeKey = (user: string) => `bridge:take:${user}`;
type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;
/** Kept at `at`, read at `now`: not from the future, and not older than `KEPT_FOR_MS`. */
const freshAt = (at: unknown, now: number): boolean => typeof at === "number" && at <= now && now - at <= KEPT_FOR_MS;

/** Keeps the form for this account, in this tab, with when. */
export const keepDraft = (user: string, draft: Draft, now: number = Date.now(), kept: Kept = window.sessionStorage): void => {
    try {
        kept.setItem(draftKey(user), JSON.stringify({ ...draft, at: now }));
    } catch {
        // (No storage: the person types it again.)
    }
};

/**
 * The form kept for this account, ONCE: it is removed as it is read, before
 * anything is done with it. `fresh`: it was kept within `KEPT_FOR_MS` and
 * names the token that was confirmed by its number, so the send may be
 * asked again by itself; otherwise it only fills the form.
 */
export const takeDraft = (user: string, now: number = Date.now(), kept: Kept = window.sessionStorage): { draft: Draft; fresh: boolean } | null => {
    try {
        const text = kept.getItem(draftKey(user));
        kept.removeItem(draftKey(user));
        if (!text) return null;
        const read = JSON.parse(text) as Record<string, unknown>;
        const of = (name: string) => (typeof read[name] === "string" ? (read[name] as string) : "");
        // (Where it is paid from: what is not such a place is the person's own balance.)
        const place = (typeof read.from === "object" && read.from !== null ? read.from : {}) as Record<string, unknown>;
        // (A tag that is no 64-bit number names no place: it is not read as another place with no tag.)
        const tag = tagOf(place.tag);
        const from: PaidFrom = tag === undefined ? OWN_BALANCE : { trustee: typeof place.trustee === "string" ? place.trustee : "", kind: typeof place.kind === "number" ? place.kind : 0, tag };
        // (The token confirmed: a token's number, or none. Without one nothing is sent by itself: the typed text is not read a second time as what was confirmed.)
        const id = typeof read.id === "number" && Number.isSafeInteger(read.id) && read.id > 0 && read.id <= 0xffffffff ? read.id : 0;
        return { draft: { token: of("token"), id, amount: of("amount"), chain: of("chain"), provider: of("provider"), receiver: of("receiver"), days: of("days"), from, label: of("label"), again: read.again === true }, fresh: id !== 0 && freshAt(read.at, now) };
    } catch {
        return null;
    }
};

// ---- the take: which one the person pressed, kept across the visit ----

/** Keeps, for this account in this tab, the take the PERSON pressed and the wallet asked about, with when. */
export const keepTake = (user: string, token: number, now: number = Date.now(), kept: Kept = window.sessionStorage): void => {
    try {
        kept.setItem(takeKey(user), JSON.stringify({ token, at: now }));
    } catch {
        // (No storage: the person presses Take again.)
    }
};

/**
 * The take kept for this account, ONCE: it is removed as it is read. Null:
 * none was kept (no take was pressed here), or it is older than
 * `KEPT_FOR_MS`, or what is there is no take's record.
 */
export const takeKeptTake = (user: string, now: number = Date.now(), kept: Kept = window.sessionStorage): number | null => {
    try {
        const text = kept.getItem(takeKey(user));
        if (text === null) return null;
        kept.removeItem(takeKey(user));
        const read = JSON.parse(text) as { token?: unknown; at?: unknown } | null;
        if (typeof read !== "object" || read === null) return null;
        const { token, at } = read;
        return typeof token === "number" && Number.isSafeInteger(token) && token >= 0 && freshAt(at, now) ? token : null;
    } catch {
        return null;
    }
};

// ---- a transfer's link ----

/**
 * WHAT IS DONE WITH A TRANSFER'S LINK. One that OPENED THE PAGE (by its
 * address) is only shown, to anybody: nothing is kept without a press.
 * One the person pasted and opened themselves is kept for whoever is
 * signed in, and shown to somebody who is not.
 */
export const linkDoes = (signedIn: boolean, by: "address" | "press"): "show" | "keep" => (by === "press" && signedIn ? "keep" : "show");
