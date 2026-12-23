import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// What the wallet's approval page shows of a request another app made of
// the wallet, and how it words it. Pure: no page, no plugin. The page
// (main.ts) reads a request from the wallet's client plugin by its id and
// draws what these functions say.
//
// The flow is the owner's (.agents/skills/psibase-app/references/asking-another-app.md, "Asking
// another app for something"). What matters here:
//   - Everything shown comes from the RECORD the plugin kept when the
//     request was made. The address carries the id and nothing else.
//   - Who is asking is the app the supervisor stamped, never a name
//     somebody typed. It is the largest thing on the page and it is on the
//     button.
//   - Whether this user approved that app before is the plugin's own
//     record of the user's press (`first_time`, `first_approved`). This
//     page never works it out from anything else.

import { NO_TAG, tagOf } from "../lib/addresses";

/** Where funds are, as the token service addresses them. */
export type Address = {
    trustee: string;
    beneficiary: string;
    kind: number;
    /**
     * The tag, as the plugin wrote it: a number of 64 bits, 0 for none (a
     * bare number up to 2^53 - 1, else its decimal digits in a string).
     * Read with `tagOf` only: never as a float.
     */
    tag: number | string;
    /** The tag as the name it is, when it is one (the plugin's word); else empty. */
    name: string;
};

/** The limits of a standing permission, as an app proposed them. */
export type Limits = { each: string; total: string; days: number };

/** A request as the wallet's plugin answers it to the wallet's own view (`request(id)`). */
export type Requested = {
    id: string;
    /** The app whose view started it, and the app whose plugin sent it: the host's stamps. */
    asker: string;
    sender: string;
    /** The account it was made as. */
    user: string;
    /** "payment", "payments", "permission", "balances", "accept". */
    what: string;
    token: number;
    /** For a payment: the amount with the token's places, and the same in the smallest unit. */
    amount: string;
    units: string;
    /** For a payment: where the funds are taken from and where they go. */
    from: Address;
    to: Address;
    memo: string;
    /**
     * While pending: whether the asker also asked to do the like in future,
     * and the limits it proposed. Once decided it is no longer what was
     * asked: it is the permission the USER gave with the decision, with the
     * user's limits, or nothing when none was given.
     */
    standing?: Limits | null;
    /** Seconds since 1970. */
    made: number;
    expires: number;
    /** "pending", "approved", "declined". */
    state: string;
    /** Nothing was approved for this app and this destination by this user on this device before. */
    first_time: boolean;
    /** When the first approval was given: seconds since 1970. */
    first_approved?: number | null;
    /** Once decided: a path on the asking app's own site to return to. */
    back?: string | null;
    /**
     * For "payments": the transfers of ONE action of the asking app, asked
     * under this one question, in the order they are made. All of them are
     * approved, or none. (One payment is `token`, `amount`, `from`, `to`
     * and `memo` above, which are empty for a set.)
     */
    payments?: Part[] | null;
};

/** One transfer of a set (`Requested.payments`). */
export type Part = {
    token: number;
    amount: string;
    units: string;
    from: Address;
    to: Address;
    memo: string;
};

/**
 * What the page reads of a token itself, from the wallet's own plugin, to
 * say of a token the user is asked to hold. Absent: it could not be read.
 */
export type TokenFacts = { issuer: string; unrecallable: boolean; unfreezable: boolean };

/** A request with the label of its token ("alice.gold", "#7"), which the page reads from the plugin. */
export type Asking = Requested & {
    label: string;
    facts?: TokenFacts;
    /** For a set: the label of each transfer's token, in the set's order. */
    labels?: string[];
};

/**
 * How a token is called: the wallet's plugin's `label`, as it is; "#7"
 * for a token the plugin could not read.
 */
export const labelOf = (
    token: { label?: string } | null | undefined,
    id: number,
): string => token?.label || `#${id}`;

/** What the page shows. */
export type Screen =
    /** No id in the address, or nothing can be shown or decided under it here. */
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
    /** Decided, or its time ran out while this page had it. */
    | { kind: "over"; ask: Asking; how: "approved" | "declined" | "expired" };

/**
 * Whether a failure of the plugin is its ONE answer for an id nothing can
 * be shown or decided under here (never asked, used, expired, withdrawn,
 * another account's): its message begins `no-request: `. Any other failure
 * is "no answer", which is never shown as "no such request".
 */
export const isNoRequest = (message: string): boolean =>
    message.startsWith("no-request: ");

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
    return accountNamePattern.test(user) ? user : undefined;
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

/**
 * Which screen a plugin's answer leads to, for the account the wallet is
 * open as. The plugin answers only for that account; a record of another
 * is shown as nothing all the same.
 */
export function screenFor(
    ask: Asking | null | undefined,
    openAs: string | null,
    nowSeconds: number,
): Screen {
    if (!ask || !openAs || ask.user !== openAs) return { kind: "unknown" };
    // THE READ GRANT (APP-READ-GRANT.md): an app asks to read the user's
    // balances and accepted tokens. It is decided here like a payment;
    // once decided the plugin keeps the answer and not the request.
    if (isReadAsk(ask))
        return ask.state !== "pending"
            ? { kind: "unknown" }
            : ask.expires && nowSeconds >= ask.expires
              ? { kind: "over", ask, how: "expired" }
              : { kind: "decide", ask };
    // TO HOLD A TOKEN (APP-REQUESTS.md, 3): decided here; approved, the
    // asking app's next try adds the acceptance and the record is used up.
    if (isAcceptAsk(ask)) {
        if (ask.state === "pending")
            return ask.expires && nowSeconds >= ask.expires
                ? { kind: "over", ask, how: "expired" }
                : { kind: "decide", ask };
        if (ask.state === "approved" || ask.state === "declined")
            return { kind: "over", ask, how: ask.state };
        return { kind: "unknown" };
    }
    // A kind this page does not know is never shown as a payment, and a
    // set is shown whole or not at all.
    const whole = isSetAsk(ask)
        ? (ask.payments?.length ?? 0) >= 2 &&
          ask.payments!.every((part) => part.amount && part.to && part.from)
        : ask.what === "payment" && !!ask.amount && !!ask.to && !!ask.from;
    if (!whole) return { kind: "unsupported", app: asker(ask) };
    if (ask.state === "pending")
        return ask.expires && nowSeconds >= ask.expires
            ? { kind: "over", ask, how: "expired" }
            : { kind: "decide", ask };
    if (ask.state === "approved" || ask.state === "declined")
        return { kind: "over", ask, how: ask.state };
    return { kind: "unknown" };
}

/** A request to hold a token the user does not hold: a token, no amount, nothing moves. */
export const isAcceptAsk = (ask: Requested): boolean => ask.what === "accept";

/** The several transfers of one action under one question: all of them or none. */
export const isSetAsk = (ask: Requested): boolean => ask.what === "payments";

/**
 * Each transfer of a set as the ONE payment it would be alone, so that it
 * is said in a payment's own words; a payment is itself.
 */
export function partsOf(ask: Asking): Asking[] {
    if (!isSetAsk(ask)) return [ask];
    return (ask.payments ?? []).map((part, at) => ({
        ...ask,
        ...part,
        what: "payment",
        payments: null,
        label: ask.labels?.[at] || `#${part.token}`,
    }));
}

/** A request for the read grant: no token, no amount, nothing moves. */
export const isReadAsk = (ask: Requested): boolean => ask.what === "balances";

/**
 * What a read grant shares, in plain words: what is shared and with
 * whom. It does not say the data stays on the device: the wallet cannot
 * hold the app to that.
 */
export const READ_SCOPE =
    "your balances; what waits for you to accept; which tokens you have accepted or rejected";

/** What the page says once the user has decided about a read grant. */
export function readDecidedWords(ask: Requested, allowed: boolean): Words {
    const who = name(asker(ask));
    return allowed
        ? [
              who,
              ` can now read, on this device: ${READ_SCOPE}. You take this back in the wallet's Settings, under "Apps that can read your balances".`,
          ]
        : [
              who,
              " reads nothing of yours. It is not asked about again until you have the wallet forget your answer, in Settings.",
          ];
}

/**
 * The app the user has to read: the one whose view started the request,
 * as the supervisor stamped it. When another app's plugin sent it, that
 * app is named too (`sender`).
 */
export const asker = (ask: Requested): string => ask.asker || ask.sender;
export const sender = (ask: Requested): string | undefined =>
    ask.sender && ask.asker && ask.sender !== ask.asker
        ? ask.sender
        : undefined;

/** An account's own balance: itself as both, no type, no tag. */
const isOwn = (a: Address) =>
    a.trustee === a.beneficiary && a.kind === 0 && tagOf(a.tag) === NO_TAG;

/**
 * How a sub-account is called. Its name is its tag (the owner's rule: the
 * name is kept where the hash would be), and the PLUGIN says which tags
 * are names (`name`): one rule, in one place. A tag that is no name is
 * told apart by its number, whole and in decimal digits (never hex, never
 * cut short: two tags that differ in their last digit are two accounts).
 */
const called = (a: Address): string => {
    if (a.name) return ` “${a.name}”`;
    const tag = tagOf(a.tag);
    return tag === undefined || tag === NO_TAG ? "" : ` tagged ${tag}`;
};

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
    if (a.trustee === me && a.beneficiary === me)
        return [`your account${called(a)}`];
    if (a.beneficiary === me)
        return [`your account${called(a)} at `, name(a.trustee)];
    if (a.trustee === a.beneficiary)
        return [`the account${called(a)} of `, name(a.trustee)];
    return [
        `the account${called(a)} `,
        name(a.trustee),
        " holds for ",
        name(a.beneficiary),
    ];
}

/** Out of what another account holds for the user, into the user's own balance. */
export const comesHome = (ask: Requested, me: string): boolean =>
    !!ask.from &&
    !!ask.to &&
    ask.from.beneficiary === me &&
    ask.from.trustee !== me &&
    isOwn(ask.to) &&
    ask.to.trustee === me;

/** Whether the funds are still the user's afterwards (held for them). */
export const staysMine = (ask: Requested, me: string): boolean =>
    !!ask.to && ask.to.beneficiary === me;

/** The account that has the funds afterwards, when it is not the user. */
export const receiver = (ask: Requested, me: string): string | undefined =>
    ask.to && ask.to.beneficiary !== me ? ask.to.beneficiary : undefined;

/** "5.0000 psi" */
export const amountText = (ask: Asking): string =>
    `${ask.amount} ${ask.label}`.trim();

/** What is asked, in one sentence. */
export function askWords(ask: Asking, me: string): Words {
    if (isReadAsk(ask))
        return [
            name(asker(ask)),
            ` wants to read, on this device: ${READ_SCOPE}.`,
        ];
    if (isAcceptAsk(ask))
        return [
            `Hold ${ask.label} in your balance? `,
            name(asker(ask)),
            " asks, so that it can give you what it has for you.",
        ];
    // A SET: the line over its transfers, each of which is then said as
    // the payment it is (`partsOf`).
    if (isSetAsk(ask))
        return [
            `${ask.payments?.length ?? 0} transfers, together: all of them or none.`,
        ];
    if (!ask.from || !ask.to) return [];
    // HOME: out of what an app holds for the user, into the user's own balance.
    if (comesHome(ask, me))
        return [
            `Take ${amountText(ask)} out of your account${called(ask.from)} at `,
            name(ask.from.trustee),
            " into your balance.",
        ];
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
export function meaningWords(ask: Requested, me: string): Words {
    if (isReadAsk(ask))
        return [
            "Nothing is moved, and it cannot move anything. It is told your own balances, not what others hold for you. It reads them without asking again until you take this back in the wallet's Settings.",
        ];
    if (isAcceptAsk(ask)) return acceptMeaning(ask as Asking);
    // (A set: said with each of its transfers.)
    if (isSetAsk(ask) || !ask.to) return [];
    if (comesHome(ask, me))
        return [
            "It is yours already: ",
            name(ask.from!.trustee),
            " holds it for you. After this it is in your own balance.",
        ];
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

/**
 * What holding a token means, and what the wallet itself read of the
 * token: who issued it, and what its issuer can still do to what the
 * user holds of it. A token's name is never taken as proof of what it is.
 */
export function acceptMeaning(ask: Asking): Words {
    const first =
        "You do not hold it yet. Nothing is moved by this. Once you hold it, anyone can send it to you. ";
    if (!ask.facts)
        return [first, "The wallet could not read who issued it: a name alone proves nothing."];
    const can = [
        ask.facts.unrecallable ? null : "take it back from you",
        ask.facts.unfreezable ? null : "freeze what you hold",
    ].filter((what): what is string => !!what);
    return [
        first,
        "It is issued by ",
        name(ask.facts.issuer),
        ": a name alone proves nothing. ",
        can.length
            ? `Its issuer can ${can.join(" and ")}.`
            : "Its issuer can neither take it back from you nor freeze what you hold.",
    ];
}

/** The line over the asking app's name: what kind of thing is asked. */
export const headingWords = (ask: Requested): string =>
    isAcceptAsk(ask)
        ? "This app asks you to hold a token"
        : isReadAsk(ask)
          ? "This app asks to read your balances"
          : "This app asks to move your tokens";

/** The button that approves: who and what, so that it cannot be pressed unread. */
export const approveLabel = (ask: Asking): string =>
    isAcceptAsk(ask)
        ? `Hold ${ask.label}, asked by @${asker(ask)}`
        : isReadAsk(ask)
        ? `Let @${asker(ask)} read these`
        : `Approve ${listed(partsOf(ask).map(amountText))} for @${asker(ask)}`;

/** "a", "a and b", "a, b and c". */
export const listed = (items: string[]): string =>
    items.length < 2
        ? items.join("")
        : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;

/**
 * Everything a decided request was about, in sentences: one payment's
 * sentence, or each transfer of a set.
 */
export function allWords(ask: Asking, me: string): Words {
    if (!isSetAsk(ask)) return askWords(ask, me);
    return partsOf(ask).flatMap((part, at) => [
        ...(at ? [" "] : []),
        ...askWords(part, me),
    ]);
}

/** The quiet line about earlier approvals, from the plugin's record alone. */
export function historyWords(ask: Requested, locale?: string): Words {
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

/**
 * When the app also asked to do the like in future without asking: said,
 * so that nothing asked is hidden, and not given here. This page approves
 * the one payment as it was asked.
 */
export function standingWords(ask: Requested): Words {
    // Only while it waits is `standing` what the app asked.
    if (!ask.standing || ask.state !== "pending") return [];
    return [
        name(asker(ask)),
        " also asked to make payments like this one without asking again. That is not given here: you approve this one payment.",
    ];
}

/**
 * The same asking, worded as an offer, for the page that may give it: the
 * limits are the app's proposal. The permission is for this app, this
 * token and this destination.
 */
export function standingOffer(ask: Asking): Words {
    if (!ask.standing || ask.state !== "pending") return [];
    const { each, total, days } = ask.standing;
    return [
        name(asker(ask)),
        ` also asks to make payments like this one without asking again: up to ${each} ${ask.label} each, and ${total} ${ask.label} in any ${days === 1 ? "one day" : `${days} days`}.`,
    ];
}

/** The button that approves the payment and gives that permission as proposed. */
export const standingLabel = (ask: Asking): string =>
    `Approve, and allow @${asker(ask)} this in future`;

/**
 * How long Approve is not live after the request comes on screen, and
 * again each time the page comes back into view or regains focus.
 */
export const SETTLE_MS = 1000;

/**
 * Milliseconds until that time is over at `now`; 0 when it is. All three
 * are readings of one clock. A request that is not on screen (`shownAt`
 * null) has the whole time ahead of it.
 */
export function settleLeft(
    now: number,
    shownAt: number | null,
    focusedAt: number,
): number {
    if (shownAt === null) return SETTLE_MS;
    return Math.max(0, SETTLE_MS - (now - Math.max(shownAt, focusedAt)));
}

/**
 * Whether Approve may act at `now`.
 *
 * A person reaches this page by a navigation the ASKING app starts, at a
 * moment of its choosing. It can get two quick presses out of somebody on
 * its own page (a button that needs two taps, a game): the first leads
 * here and the second lands where Approve is. So Approve is not live until
 * the request has been on screen for a moment, and the moment starts again
 * whenever the page comes back into view or regains focus, since putting
 * another window in front and taking it away is the same trick. Never
 * while the page is not visible.
 *
 * Decline is not held: a decline nobody meant costs one more question.
 */
export const mayApprove = (
    now: number,
    shownAt: number | null,
    focusedAt: number,
    visible: boolean,
): boolean =>
    visible && shownAt !== null && settleLeft(now, shownAt, focusedAt) === 0;

/** Whole minutes left to decide; 0 when it is over. */
export function minutesLeft(ask: Requested, nowSeconds: number): number {
    return Math.max(0, Math.ceil((ask.expires - nowSeconds) / 60));
}

/**
 * Where the page sends the user back to: the PATH the plugin kept, on the
 * asking app's own site and nowhere else. The plugin takes only a path
 * when the request is made; the page still builds the address itself and
 * goes only if it is on that site, whatever it is told.
 */
export function backAddress(
    back: string | null | undefined,
    app: string,
    pageHost: string,
): string | undefined {
    if (!back || !app) return undefined;
    // One slash and then no second one (nor a backslash, which a browser
    // reads as a slash): "//host" names another site.
    if (!/^\/(?![/\\])/.test(back)) return undefined;
    const root = pageHost.split(".").slice(1).join(".");
    if (root === "") return undefined;
    const site = `https://${app}.${root}`;
    let url: URL;
    try {
        url = new URL(back, `${site}/`);
    } catch {
        return undefined;
    }
    return url.origin === new URL(site).origin ? url.href : undefined;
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

/** What the page knows of a token for the balance lines. */
export type Have = { balance?: string; precision?: number };

/**
 * What the user has and what is left, for each token a request takes out
 * of their own balance: "You have 12.0000 psi. After this: 7.0000 psi."
 * Or that it cannot be paid. ONE line for a token, however many transfers
 * of a set move it, counted in the order they are made: what leaves the
 * user's own balance, and what the same request brings into it (out of
 * what an app holds for them) before the next leaves. A token whose
 * balance is not known has no line; a request that takes nothing out of
 * the user's own balance has none.
 */
export function balanceTexts(
    ask: Asking,
    me: string,
    have: Record<number, Have | undefined>,
): { text: string; enough: boolean }[] {
    const mine = (address: Address | null | undefined) =>
        !!address && isOwn(address) && address.trustee === me;
    const parts = partsOf(ask);
    const lines: { text: string; enough: boolean }[] = [];
    for (const first of parts) {
        const same = parts.filter((part) => part.token === first.token);
        if (same.find((part) => mine(part.from)) !== first) continue;
        const { balance, precision } = have[first.token] ?? {};
        if (balance === undefined || precision === undefined) continue;
        const start = units(balance, precision);
        // What moves is the count the plugin recorded, not a reading of the decimal.
        if (start === undefined || !same.every((part) => /^\d+$/.test(part.units))) continue;
        let [left, enough] = [start, true];
        for (const part of same) {
            if (mine(part.from)) left -= BigInt(part.units);
            if (left < 0n) enough = false;
            if (mine(part.to)) left += BigInt(part.units);
        }
        lines.push({
            text: enough
                ? `You have ${balance} ${first.label}. After this: ${decimal(left, precision)} ${first.label}.`
                : `You have ${balance} ${first.label}: not enough for this.`,
            enough,
        });
    }
    return lines;
}

/** The same for ONE payment, with what is known of its token: its line, or nothing. */
export const balanceText = (
    ask: Asking,
    me: string,
    balance: string | undefined,
    precision: number | undefined,
): { text: string; enough: boolean } | undefined =>
    balanceTexts(ask, me, { [ask.token]: { balance, precision } })[0];

// ------------------------------------------- whose session this page is under

/**
 * WHETHER ANYTHING OF A REQUEST MAY BE DRAWN. The approval page is a
 * document of the wallet's own host, loaded with THAT HOST'S session,
 * and is told in its address which account the request was made as
 * (`user`). Shown on top in the dock, the account in the address is the
 * dock's; if the wallet's host is entered as another, the page could show
 * one account's figures while approving for another. So: only when the
 * wallet's host says (`/common/whoami`) that it is entered as that very
 * account. `whoami`: the account, `null` for nobody, `undefined` where
 * the host could not be asked. Anything else draws nothing of the
 * request and asks the plugin nothing about it.
 *
 * IN THE DOCK since 2026-12-10 `whoami` is THE DOCK'S ACCOUNT, as the dock
 * said it (main.ts `hostAccount`): nothing enters the wallet's own host
 * there, and the page's reads and its answer all go through the dock's
 * supervisor as that one account. The rule is the same: only for the
 * account the request was made as.
 */
export const mayDraw = (
    whoami: string | null | undefined,
    user: string | undefined,
): boolean => typeof whoami === "string" && whoami !== "" && whoami === user;

/** The one line shown instead: who the wallet is open as here, and who was asked for. */
export const notOpenAs = (
    whoami: string | null | undefined,
    user: string | undefined,
): Words => [
    "The wallet is open as ",
    whoami ? { account: whoami } : "nobody",
    " here",
    ...(user ? [", not as ", { account: user } as const] : []),
    ".",
];
