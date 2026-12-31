// FOR TESTS: an action WRITTEN BY NAME, turned to what the host holds, which is its numbers. A test says
// `tokens` and `credit` where it means them; the host's own code is handed numbers and numbers no name of an
// action's on the way to a signature. The turn is the host's one codec (../host/transaction.ts `numbered`, `sentBy`),
// so a name a test writes is numbered exactly as a name the host numbers.
//
// AND WHAT BESIDE THE ACTIONS A TEST WRITES BY NAME: a page's app, a channel, and the claims of a check. The host
// holds each account of those by its NUMBER (a page's app and who signs with the name beside it); a test says `shop`
// and `tokens` and `once`, and the turn is here, by the same codec.
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { Claims } from "../host/consent";
import type { Channel } from "../host/host";
import type { App } from "../host/origin";
import { type PackedAction, accountNumber, numbered, sentBy } from "../host/transaction";
import { actionMethod, methodName } from "../method-number";

/**
 * An account a test writes by name, as its number; 0, THE NUMBER OF NO ACCOUNT, for a text that is no account's
 * literal name. An account a test holds by number already (one that no name gives) stays that number, and anything
 * else a test hands in to be refused stays what it is.
 */
export const numberNamed = (account: unknown): bigint => (typeof account === "string" ? (accountNumber(account) ?? 0n) : (account as bigint));

/** A page's app a test writes by name, as whoever read the page's origin holds it: the name with its number. */
export const pageNamed = (name: string): App => ({ name, number: numberNamed(name) });

/** A channel a test writes by its app's name, as whoever opens one makes it: with the app's number. */
export const channelOf = (channel: Omit<Channel, "number">): Channel => ({ ...channel, number: numberNamed(channel.app) });

/** How a service joined, where a test writes the word: the library's number for it (1 once, 2 standing). Anything else stays as written. */
const howNamed = (how: unknown): number => (how === "once" ? 1 : how === "standing" ? 2 : (how as number));

/**
 * THE CLAIMS OF A CHECK AS A TEST WRITES THEM: who signs, the page's app, `under` and each joined service BY NAME (or
 * by a number, for an account no name gives), and how a service joined by its word.
 */
export type ClaimsNamed = Omit<Claims, "user" | "page" | "under" | "joined"> & {
    user: string;
    page: string;
    under: string | bigint | undefined;
    joined?: readonly { service: string | bigint; how: string | number }[];
};

/** `written` as the check is handed it: each name numbered. What is no list, and an entry that is no record, stay as written (a test of a refusal hands them in). */
export const claimsNamed = (written: ClaimsNamed): Claims => {
    const { user, page, under, joined, ...rest } = written;
    const entries: unknown = joined;
    return {
        ...rest,
        user: { name: user, number: numberNamed(user) },
        page: pageNamed(page),
        under: under === undefined ? undefined : numberNamed(under),
        ...(entries === undefined
            ? {}
            : {
                  joined: (Array.isArray(entries)
                      ? entries.map((one: unknown) =>
                            one && typeof one === "object" ? { ...one, service: numberNamed((one as { service?: unknown }).service), how: howNamed((one as { how?: unknown }).how) } : one,
                        )
                      : entries) as Claims["joined"],
              }),
    };
};

/** An action a test writes by name, as a transaction the host holds has it: service and method by number. */
export const byNumber = <A extends { service: string; method: string; data: Uint8Array }>(a: A): { service: bigint; method: bigint; data: Uint8Array } => numbered(a);

/**
 * An action the host holds, as a test reads it: the service's name and the method's AS THE NUMBERS SPELL THEM (a
 * method's number spells its name in small letters, so `publishAccount` reads `publishaccount`).
 */
export const spelt = (a: { service: bigint; method: bigint }): { service: string; method: string } => ({ service: accountName(a.service), method: methodName(a.method) });

/**
 * A reader of an action the host holds, for a test that knows the names it expects: `service.method`, the method
 * written as the one of `methods` WHOSE NUMBER THE ACTION HAS (so a test reads `publishAccount` as it writes it, and
 * the compare is of numbers), and as the number spells it where it is none of them.
 */
export const writtenWith =
    (...methods: string[]) =>
    (a: { service: bigint; method: bigint }): string =>
        `${accountName(a.service)}.${methods.find((m) => actionMethod(m) === a.method) ?? methodName(a.method)}`;

/** Actions a test writes by name, each with its sender, as `packTransaction` takes them. */
export const named = (actions: readonly { sender: string; service: string; method: string; data: Uint8Array }[]): PackedAction[] => actions.flatMap((a) => sentBy(a.sender, [numbered(a)]));
