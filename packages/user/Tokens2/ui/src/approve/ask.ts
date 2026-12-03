// What the wallet's approval page shows of a request another app made of
// the wallet, and how it words it. Pure: no page, no plugin. The page
// (main.ts) reads a request from the wallet's client plugin by its id and
// draws what these functions say.
//
// The flow is the owner's (.claude/skills/psibase-app/SKILL.md, "Asking
// another app for something"). What matters here:
//   - Everything shown comes from the RECORD the plugin kept when the
//     request was made. The address carries the id and nothing else.
//   - Who is asking is the app the supervisor stamped, never a name
//     somebody typed. It is the largest thing on the page and it is on the
//     button.
//   - Whether this user approved that app before is the plugin's own
//     record of the user's press (`first_time`, `first_approved`). This
//     page never works it out from anything else.

/** Where funds are, as the token service addresses them. */
export type Address = {
    trustee: string;
    beneficiary: string;
    kind: number;
    /** Empty, or 32 hex digits. */
    tag: string;
};

/** A request as the plugin answers it (its `decision(id)`). */
export type Asking = {
    id: string;
    /** The app whose plugin asked, and the app whose view started it. */
    app: string;
    origin: string;
    /** "payment", "permission", "balances", "deposit". */
    what: string;
    /** "waiting", "allowed", "declined", "expired", "overtaken", "asked-of-another". */
    status: string;
    token_id: number;
    /** The token's label: "PSI", "#7". */
    token: string;
    /** For a standing permission, as the app asked. */
    each: string;
    total: string;
    days: number;
    /** Seconds since 1970. */
    asked_at: number;
    /** The account the request was asked of. */
    asked_of?: string | null;
    /** Until when it can be decided, seconds since 1970. */
    decide_by?: number | null;
    /** For a payment: the amount as a decimal with the token's places. */
    amount?: string | null;
    /** For a payment: where the funds are taken from and where they go. */
    from?: Address | null;
    to?: Address | null;
    memo?: string | null;
    /** Nothing was approved for this app (and this destination) by this user on this device before. */
    first_time?: boolean | null;
    /** When the first approval was given: seconds since 1970. */
    first_approved?: number | null;
    /** Where to return the user, once the request is decided. */
    back?: string | null;
};

/** What the page shows. */
export type Screen =
    /** No id in the address, or the plugin knows no such request. */
    | { kind: "unknown" }
    /** A request of a kind this page does not show. */
    | { kind: "unsupported"; app: string }
    /**
     * Made as another account than the wallet is open as. `askedOf` is
     * that account when this device knows it (it is connected to the
     * wallet here); otherwise nothing is named.
     */
    | { kind: "another-user"; askedOf: string | null; openAs: string | null }
    /** To be decided. */
    | { kind: "decide"; ask: Asking }
    /** Decided, expired or withdrawn. */
    | {
          kind: "over";
          ask: Asking;
          how: "allowed" | "declined" | "expired" | "overtaken";
      };

/**
 * The id the address names: `?request=<id>`. An id is the plugin's; this
 * only refuses what could not be one. Nothing of the REQUEST is read from
 * the address but this.
 */
export function requestId(search: string): string | undefined {
    const id = new URLSearchParams(search).get("request") ?? "";
    return /^[A-Za-z0-9_-]{8,128}$/.test(id) ? id : undefined;
}

/**
 * The account the asking app says it ran as: `&user=<account>` (the
 * owner's design: the app the user comes from may be open as another
 * account than the wallet, so it says which). It is a HINT for one thing:
 * which account to offer to switch the wallet to. It decides nothing. The
 * request is read only after the wallet is open as that account, and then
 * the plugin's record under that account is the truth.
 */
export function requestUser(search: string): string | undefined {
    const user = new URLSearchParams(search).get("user") ?? "";
    return /^[a-z0-9][a-z0-9-]{0,17}$/.test(user) ? user : undefined;
}

/**
 * Whether the wallet has to be switched before anything is read, from the
 * address's hint: the screen to show, or nothing when the wallet is open
 * as the hinted account (or no account was hinted). The account is named
 * on the screen only if it is one of those connected to the wallet on
 * this device: a name the device does not know is not repeated from a
 * link, and the user chooses in the ordinary chooser.
 */
export function switchFirst(
    hinted: string | undefined,
    openAs: string | null,
    connected: string[],
): Screen | undefined {
    if (!hinted || hinted === openAs) return undefined;
    return {
        kind: "another-user",
        askedOf: connected.includes(hinted) ? hinted : null,
        openAs,
    };
}

/** Which screen a plugin's answer leads to, for the account the wallet is open as. */
export function screenFor(
    ask: Asking | null | undefined,
    openAs: string | null,
): Screen {
    if (!ask) return { kind: "unknown" };
    if (
        ask.status === "asked-of-another" ||
        (ask.asked_of && ask.asked_of !== openAs)
    ) {
        // Nothing of the request is shown under another account.
        return ask.asked_of
            ? { kind: "another-user", askedOf: ask.asked_of, openAs }
            : { kind: "unknown" };
    }
    if (ask.what !== "payment" || !ask.amount || !ask.to || !ask.from)
        return { kind: "unsupported", app: asker(ask) };
    if (ask.status === "waiting") return { kind: "decide", ask };
    if (
        ask.status === "allowed" ||
        ask.status === "declined" ||
        ask.status === "expired" ||
        ask.status === "overtaken"
    )
        return { kind: "over", ask, how: ask.status };
    return { kind: "unknown" };
}

/**
 * The app the user has to read: the one whose view started the request,
 * as the supervisor stamped it. When another app's plugin sent it, that
 * app is named too (`sender`).
 */
export const asker = (ask: Asking): string => ask.origin || ask.app;
export const sender = (ask: Asking): string | undefined =>
    ask.app && ask.origin && ask.app !== ask.origin ? ask.app : undefined;

/** An account's own balance: itself as both, no type, no tag. */
const isOwn = (a: Address) =>
    a.trustee === a.beneficiary && a.kind === 0 && a.tag === "";

/**
 * A sub-account's name: the tag's bytes as text, when they are text (the
 * owner's rule: the name is kept where the hash would be). Zero bytes pad
 * the end. Anything else is not a name.
 */
export function tagName(tag: string): string | undefined {
    if (!/^[0-9a-f]{32}$/i.test(tag)) return undefined;
    const bytes = (tag.match(/../g) ?? []).map((pair) => parseInt(pair, 16));
    let end = bytes.length;
    while (end > 0 && bytes[end - 1] === 0) end--;
    const text = bytes.slice(0, end);
    if (text.length === 0 || text.some((b) => b < 0x20 || b > 0x7e))
        return undefined;
    const name = String.fromCharCode(...text);
    return name.trim() === name ? name : undefined;
}

/**
 * A sentence in which the account names are marked, so that the page shows
 * each one as a name (the `@` mark and the one style every account name
 * has) and never as plain text. Only names the PROGRAM writes are marked:
 * what a user or an app wrote (a memo) is never one of these.
 */
export type Words = (string | { account: string })[];
const name = (account: string) => ({ account });

/** The same sentence as plain text, each name with its mark: "to @shop". */
export const plain = (words: Words): string =>
    words.map((w) => (typeof w === "string" ? w : `@${w.account}`)).join("");

/** Where funds are, in a person's words, for the user `me`. */
export function placeWords(a: Address, me: string): Words {
    if (isOwn(a))
        return a.trustee === me ? ["your balance"] : [name(a.trustee)];
    const called = tagName(a.tag);
    if (a.trustee === me && a.beneficiary === me)
        return [called ? `your account “${called}”` : "an account of yours"];
    if (a.beneficiary === me) return ["your account at ", name(a.trustee)];
    if (a.trustee === a.beneficiary) return [name(a.trustee)];
    return [
        "the account ",
        name(a.trustee),
        " holds for ",
        name(a.beneficiary),
    ];
}

/** Whether the funds are still the user's afterwards (held for them). */
export const staysMine = (ask: Asking, me: string): boolean =>
    !!ask.to && ask.to.beneficiary === me;

/** The account that has the funds afterwards, when it is not the user. */
export const receiver = (ask: Asking, me: string): string | undefined =>
    ask.to && ask.to.beneficiary !== me ? ask.to.beneficiary : undefined;

/** "5.0000 PSI" */
export const amountText = (ask: Asking): string =>
    `${ask.amount ?? ""} ${ask.token}`.trim();

/** What is asked, in one sentence. */
export function askWords(ask: Asking, me: string): Words {
    if (!ask.from || !ask.to) return [];
    return [
        `Move ${amountText(ask)} from `,
        ...placeWords(ask.from, me),
        " to ",
        ...placeWords(ask.to, me),
        ".",
    ];
}

/**
 * What it means for the user, under the sentence. A name is never put in
 * the possessive: the sentence is turned so that the name stands whole.
 */
export function meaningWords(ask: Asking, me: string): Words {
    if (!ask.to) return [];
    if (staysMine(ask, me)) {
        return ask.to.trustee === me
            ? ["It stays yours."]
            : [
                  "It stays yours: ",
                  name(ask.to.trustee),
                  " holds it for you and gives it back under its own rules.",
              ];
    }
    return [name(ask.to.beneficiary), " will own it."];
}

/** The button that approves: who and what, so that it cannot be pressed unread. */
export const approveLabel = (ask: Asking): string =>
    `Approve ${amountText(ask)} for @${asker(ask)}`;

/** The quiet line about earlier approvals, from the plugin's record alone. */
export function historyWords(ask: Asking, locale?: string): Words {
    const who = name(asker(ask));
    if (ask.first_time || !ask.first_approved)
        return [
            "You have not approved anything for ",
            who,
            " on this device before.",
        ];
    const day = new Date(ask.first_approved * 1000).toLocaleDateString(locale, {
        year: "numeric",
        month: "long",
        day: "numeric",
    });
    return ["You first approved ", who, ` here on ${day}.`];
}

/** Whole minutes left to decide, or undefined when the request has no end; 0 when it is over. */
export function minutesLeft(
    ask: Asking,
    nowSeconds: number,
): number | undefined {
    if (!ask.decide_by) return undefined;
    return Math.max(0, Math.ceil((ask.decide_by - nowSeconds) / 60));
}

/**
 * Where the page may send the user back to: the address the plugin kept,
 * and only if it is on the asking app's own site. The plugin checks this
 * when the request is made; the page does not go anywhere else even if it
 * is told to.
 */
export function backAddress(ask: Asking, pageHost: string): string | undefined {
    if (!ask.back) return undefined;
    let url: URL;
    try {
        url = new URL(ask.back);
    } catch {
        return undefined;
    }
    // This page is at <wallet>.<root>; the app's site is <app>.<root>.
    const root = pageHost.split(".").slice(1).join(".");
    if (
        url.protocol !== "https:" ||
        root === "" ||
        url.host !== `${asker(ask)}.${root}`
    )
        return undefined;
    return url.href;
}

/** The asking app's own site, for a link the user follows themselves. */
export const siteOf = (app: string, pageHost: string): string =>
    `https://${app}.${pageHost.split(".").slice(1).join(".")}/`;

/** A decimal with exactly `precision` places as a count of the smallest unit. */
export function units(amount: string, precision: number): bigint | undefined {
    const match = /^(\d+)(?:\.(\d+))?$/.exec(amount.trim());
    if (!match) return undefined;
    const frac = match[2] ?? "";
    if (frac.length > precision) return undefined;
    return BigInt(match[1] + frac.padEnd(precision, "0"));
}

/** The reverse: a count as a decimal with `precision` places. */
export function decimal(count: bigint, precision: number): string {
    const digits = count.toString().padStart(precision + 1, "0");
    return precision === 0
        ? digits
        : `${digits.slice(0, -precision)}.${digits.slice(-precision)}`;
}

/**
 * What the user has and what is left, when the payment comes out of their
 * own balance: "You have 12.0000 PSI. After this: 7.0000 PSI." Or that it
 * cannot be paid. Nothing when the balance is not known.
 */
export function balanceText(
    ask: Asking,
    me: string,
    balance: string | undefined,
    precision: number | undefined,
): { text: string; enough: boolean } | undefined {
    if (!ask.from || !isOwn(ask.from) || ask.from.trustee !== me)
        return undefined;
    if (balance === undefined || precision === undefined) return undefined;
    const have = units(balance, precision);
    const want = units(ask.amount ?? "", precision);
    if (have === undefined || want === undefined) return undefined;
    if (want > have)
        return {
            text: `You have ${balance} ${ask.token}: not enough for this.`,
            enough: false,
        };
    return {
        text: `You have ${balance} ${ask.token}. After this: ${decimal(have - want, precision)} ${ask.token}.`,
        enough: true,
    };
}
