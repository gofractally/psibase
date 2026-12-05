// ONE TOKEN'S ADDRESSES, as the page shows them.
//
// Every amount of a token is at one address: a trustee holds it for a
// beneficiary, under a kind and a tag. The page lists every address the
// user is a party of, by what it is to the user: their own balance; their
// fuel; what others hold for them, by who holds it; what they hold for
// others, by whom it is for. A payment that waits is an address like any
// other (its sender holds it for its receiver) and is listed in its group.
//
// Nothing here asks anything: these are functions of the rows the plugin
// read (`queries.addresses`), which carry each row's terms as plain yes
// and no.

import type { AddressArg } from "./commands";
import type { AddressRow } from "./schemas";

import { sumAmounts } from "./decimal";
import { isFuel } from "./wallet";

/** The kind of the temporary escrow of a payment that waits. */
export const WAITING_KIND = 1;
/** From here up a trustee gives the kinds of its escrows their meaning. */
export const FIRST_TRUSTEE_KIND = 16;

export const addressOf = (row: AddressRow): AddressArg => ({
    trustee: row.trustee,
    beneficiary: row.beneficiary,
    kind: row.kind,
    tag: row.tag,
});

export const rowKey = (row: AddressRow) =>
    `${row.trustee}/${row.beneficiary}/${row.kind}/${row.tag}`;

export const isOwnBalance = (row: AddressRow) =>
    row.trustee === row.beneficiary && row.kind === 0 && row.tag === "";

export const isWaiting = (row: AddressRow) => row.kind === WAITING_KIND;

/** A group of rows under one account, with what they add up to. */
export type Group = {
    /** The trustee (of what is held for the user) or the beneficiary. */
    account: string;
    rows: AddressRow[];
    /** The sum of the rows that were loaded. */
    total: string;
};

export type Grouped = {
    /** The user's own balance, if it has a row. */
    own?: AddressRow;
    /** What the billing service holds for the user to pay with. */
    fuel?: AddressRow;
    /** What others (and the user, for themself) hold for the user. */
    heldForMe: Group[];
    /** What the user holds for others. */
    heldForOthers: Group[];
};

const grouped = (
    rows: AddressRow[],
    by: (row: AddressRow) => string,
    precision: number,
): Group[] => {
    const groups = new Map<string, AddressRow[]>();
    for (const row of rows) {
        const list = groups.get(by(row));
        if (list) list.push(row);
        else groups.set(by(row), [row]);
    }
    return [...groups.entries()]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([account, list]) => ({
            account,
            rows: [...list].sort(
                (a, b) => a.kind - b.kind || a.tag.localeCompare(b.tag),
            ),
            total: sumAmounts(
                list.map((row) => row.amount),
                precision,
            ),
        }));
};

/**
 * The rows of one token as the page lays them out for `me`. A row the
 * user holds for themself (a pocket of their own) is among what is held
 * for them, under their own name.
 */
export const groupAddresses = (
    rows: AddressRow[],
    me: string,
    precision: number,
): Grouped => {
    const own = rows.find((row) => isOwnBalance(row) && row.trustee === me);
    const fuel = rows.find(
        (row) =>
            row.beneficiary === me &&
            isFuel({ custodian: row.trustee, kind: row.kind }),
    );
    const rest = rows.filter((row) => row !== own && row !== fuel);
    return {
        own,
        fuel,
        heldForMe: grouped(
            rest.filter((row) => row.beneficiary === me),
            (row) => row.trustee,
            precision,
        ),
        heldForOthers: grouped(
            rest.filter((row) => row.trustee === me && row.beneficiary !== me),
            (row) => row.beneficiary,
            precision,
        ),
    };
};

/** A row's terms and state as small marks in plain words. */
export type Mark = {
    text: string;
    /** `frozen` is shown as a warning; `order` as a standing order. */
    tone: "plain" | "frozen" | "order";
};

/**
 * What a row lets whom do, as `me` reads it: who may take funds out,
 * whether others may put funds in, whether it leaves only whole, whether
 * it is frozen, and whose standing orders are on it.
 */
export const marksOf = (row: AddressRow, me: string): Mark[] => {
    const marks: Mark[] = [];
    const plain = (text: string) => marks.push({ text, tone: "plain" });
    if (row.frozen) marks.push({ text: "Frozen", tone: "frozen" });
    if (isOwnBalance(row)) {
        // An own balance: what its terms say is how what others send
        // arrives (the token's own screen changes it).
        plain(
            row.terms.strangersDeposit
                ? "What others send lands"
                : "What others send waits for you",
        );
    } else {
        const sameAccount = row.trustee === row.beneficiary;
        if (row.terms.trusteeWithdraws && row.terms.beneficiaryWithdraws) {
            plain(
                sameAccount
                    ? "You may withdraw"
                    : row.trustee === me
                      ? `You and ${row.beneficiary} may withdraw`
                      : row.beneficiary === me
                        ? `You and ${row.trustee} may withdraw`
                        : `${row.trustee} and ${row.beneficiary} may withdraw`,
            );
        } else if (row.terms.trusteeWithdraws) {
            plain(
                row.trustee === me
                    ? "Only you may withdraw"
                    : `Only ${row.trustee} may withdraw`,
            );
        } else if (row.terms.beneficiaryWithdraws) {
            plain(
                row.beneficiary === me
                    ? "Only you may withdraw"
                    : `Only ${row.beneficiary} may withdraw`,
            );
        }
        if (!isWaiting(row)) {
            if (row.terms.strangersDeposit) plain("Anyone may deposit");
            if (row.terms.keptAtZero) plain("Kept when empty");
        }
        if (row.terms.allOrNothing) plain("All or nothing");
    }
    const order = (account: string) =>
        marks.push({
            text:
                account === me
                    ? "Your standing order"
                    : `${account}'s standing order`,
            tone: "order",
        });
    if (row.trusteeProves) order(row.trustee);
    if (row.beneficiaryProves && row.beneficiary !== row.trustee)
        order(row.beneficiary);
    return marks;
};

/** Whether `me` has placed their own standing order on the row. */
export const myOrder = (row: AddressRow, me: string) =>
    (row.trustee === me && row.trusteeProves) ||
    (row.beneficiary === me && row.beneficiaryProves);

/**
 * What `me` can do with a row, by their part in it and its terms. A frozen
 * row gives nothing up and takes nothing in (for everybody but the
 * token's issuer, who has its own buttons).
 */
export const actionsOf = (row: AddressRow, me: string) => {
    const mine =
        (row.trustee === me && row.terms.trusteeWithdraws) ||
        (row.beneficiary === me && row.terms.beneficiaryWithdraws);
    const has = /[1-9]/.test(row.amount);
    const open = !row.frozen;
    const waiting = isWaiting(row);
    const own = isOwnBalance(row);
    return {
        /** A payment that waits for `me`: claim it, or send it back. */
        claim: waiting && open && has && row.beneficiary === me,
        /** A payment `me` sent that waits: take it back. */
        recall: waiting && open && has && row.trustee === me,
        /** Into `me`'s own balance. */
        withdraw: !waiting && !own && open && has && mine,
        /** Only all of it leaves. */
        whole: row.terms.allOrNothing,
        /** From `me`'s own balance (a party's deposit always lands). */
        deposit: !waiting && !own && open,
        /** `me`'s own standing order can be placed or withdrawn. */
        order: !waiting,
    };
};

/**
 * A tag as the name it is: its bytes as text, where they are 1 to 16
 * bytes of printable text padded with zero bytes (as the wallet's own
 * sub-accounts are tagged). Otherwise nothing.
 */
export const nameOfTag = (tag: string): string | undefined => {
    if (!/^[0-9a-f]{32}$/.test(tag)) return undefined;
    const bytes = tag.match(/../g)!.map((pair) => parseInt(pair, 16));
    let end = bytes.length;
    while (end > 0 && bytes[end - 1] === 0) end--;
    if (end === 0 || bytes.slice(0, end).some((b) => b < 0x20 || b === 0x7f))
        return undefined;
    try {
        return new TextDecoder("utf-8", { fatal: true }).decode(
            new Uint8Array(bytes.slice(0, end)),
        );
    } catch {
        return undefined;
    }
};

/**
 * The tag a name is: its UTF-8 bytes padded to 16 with zero bytes, as 32
 * hex digits. Empty: no tag. `undefined`: not a name that can be a tag.
 */
export const tagOfName = (name: string): string | undefined => {
    const text = name.trim();
    if (text === "") return "";
    if (/^[0-9a-f]{32}$/.test(text)) return text;
    const bytes = new TextEncoder().encode(text);
    if (bytes.length > 16 || bytes.some((b) => b < 0x20 || b === 0x7f))
        return undefined;
    const padded = new Uint8Array(16);
    padded.set(bytes);
    return [...padded].map((b) => b.toString(16).padStart(2, "0")).join("");
};

/** How a row is called within its group: what kind of thing it is. */
export const labelOf = (row: AddressRow): string => {
    if (isWaiting(row)) return "Payment waiting";
    if (isFuel({ custodian: row.trustee, kind: row.kind })) return "Fuel";
    const name = nameOfTag(row.tag);
    const tag = row.tag === "" ? "" : name ? ` “${name}”` : ` ${row.tag.slice(0, 8)}…`;
    return row.kind === 0 ? `Held${tag}` : `Kind ${row.kind}${tag}`;
};
