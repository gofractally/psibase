// A history entry in plain words, from the point of view of the user.
//
// An entry is worded from the kind of movement (the plugin's, which tells
// the issuer's taking apart from a party's own act) and the two places. A
// place is "holder held it for owner"; the same account twice is that
// account's own balance.
//
// What the entry did to the user's own balance is not worked out here:
// the plugin says (`effect`), from the same two places.
//
// WHOSE A PLACE IS, is told by the accounts' NUMBERS, never by their
// letters (gofractally/psibase#2608): an account whose name is hashed has
// two texts, its spelling and the `#` text of its number, and an entry
// may hold either (the wallet's plugin writes the spelling where it has
// it; a record read another way holds the number's text). `me` is the
// user as the plugin's answer names it (`user`).

import { accountNumberFromString } from "@shared/lib/account-codec";

import { formatAmount } from "./decimal";

export type ActivityLike = {
    kind: string;
    fromHolder: string;
    fromOwner: string;
    toHolder: string;
    toOwner: string;
    effect: "neither" | "incoming" | "outgoing";
    /** The wording of what is held and released names the amount. */
    amount: string;
};

export type ActivityText = {
    title: string;
    /** What it did to the user's own balance. */
    effect: "in" | "out" | "none";
};

const EFFECT = { incoming: "in", outgoing: "out", neither: "none" } as const;

/**
 * Whether two texts name the same account: by number. (Two texts that
 * differ are one account only where one of them is the `#` text of a
 * number: a spelling is one account's alone.)
 */
export const sameAccount = (a: string, b: string): boolean => {
    if (a === b) return true;
    if (!a.startsWith("#") && !b.startsWith("#")) return false;
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};
const same = sameAccount;

function title(a: ActivityLike, me: string): string {
    const amount = formatAmount(a.amount);
    const name = (account: string) => account || "someone";
    const from = { holder: name(a.fromHolder), owner: name(a.fromOwner) };
    const to = { holder: name(a.toHolder), owner: name(a.toOwner) };

    switch (a.kind) {
        case "minted":
            return "Minted";
        // Into the issuer's retired address, by a party of the address it
        // left: the user's own, or (as the issuer reads it) a holder's.
        case "burned":
            return same(from.holder, me) || same(from.owner, me)
                ? "Burned"
                : `Burned by ${from.holder}`;

        // Out of an address by the token's issuer, using its right.
        case "taken":
            if (same(from.holder, from.owner)) {
                return same(from.holder, me)
                    ? "Taken by the issuer"
                    : `Taken from ${from.holder}`;
            }
            // Not from a balance: from what one account held for another,
            // or had sent it and it was waiting.
            if (same(from.holder, me))
                return `The issuer took ${amount} you held for ${from.owner}`;
            if (same(from.owner, me))
                return `The issuer took ${amount} that ${from.holder} held for you`;
            return `Taken from what ${from.holder} held for ${from.owner}`;

        case "transferred":
            return same(from.holder, me)
                ? `Sent to ${to.holder}`
                : `Received from ${from.holder}`;

        // The issuer's own account of a movement in books it keeps: not
        // a movement the network made.
        case "reported":
            return same(from.holder, me)
                ? `Sent to ${to.holder}, reported by the issuer's contract`
                : `Received from ${from.holder}, reported by the issuer's contract`;

        // Into a transfer that waits: its sender holds it for its
        // receiver. An entry says what happened, not how things stand
        // now: the transfer may since have been accepted, declined or
        // cancelled, and each of those has its own entry.
        case "credited": {
            const sender = to.holder;
            const receiver = to.owner;
            if (same(sender, me)) return `Sent to ${receiver}, for them to accept`;
            if (same(receiver, me)) return `${sender} sent this, for you to accept`;
            // Neither: it was paid out of an escrow the user is part of.
            const holder =
                same(from.holder, me)
                    ? "you"
                    : same(from.holder, sender)
                      ? "it"
                      : from.holder;
            const owner =
                same(from.owner, me)
                    ? "you"
                    : same(from.owner, sender)
                      ? "them"
                      : from.owner;
            return `${sender} sent ${receiver} ${amount} out of what ${holder} held for ${owner}, for them to accept`;
        }
        // Out of one, to its receiver.
        case "debited":
            return same(from.holder, me)
                ? `${from.owner} accepted your transfer`
                : `Received from ${from.holder}`;
        // Out of one, back to its sender: the sender cancelled it or the
        // receiver declined it.
        case "returned":
            return same(from.holder, me)
                ? `Transfer to ${from.owner} came back`
                : `Transfer from ${from.holder} went back`;

        // Into the fuel a network's resource service holds for an account,
        // which pays for that account's transactions. Who paid is known
        // when it came from a balance.
        case "fueled": {
            const payer = same(from.holder, from.owner) ? from.holder : "";
            if (same(to.owner, me)) {
                if (same(payer, me)) return "Fuel refill";
                return payer ? `Fuel refill from ${payer}` : "Fuel refill";
            }
            if (same(payer, me)) return `Bought fuel for ${to.owner}`;
            return payer
                ? `${payer} bought fuel for ${to.owner}`
                : `Fuel was added for ${to.owner}`;
        }
        // Out of it: the service took what waited there, all of it, into
        // the credit it charges the account's transactions to
        // (gofractally/psibase#2408). Nothing was spent by this: what each
        // transaction costs comes off the credit and moves no token.
        case "fuel-used":
            return same(from.owner, me)
                ? `${to.holder} took your fuel into your credit with it`
                : `${to.holder} took the fuel of ${from.owner} into its credit`;
        // And back into it from the service: part of a price given back.
        case "fuel-returned":
            return same(to.owner, me)
                ? `${to.holder} gave fuel back`
                : `${to.holder} gave fuel back to ${to.owner}`;

        // From a balance into an escrow. Only an account itself spends
        // its balance, so who paid is known.
        case "held": {
            const payer = from.holder;
            if (same(to.holder, me)) {
                if (same(to.owner, me)) return `You set aside ${amount} for yourself`;
                if (same(payer, me))
                    return `You set aside ${amount} as held for ${to.owner}`;
                if (same(payer, to.owner))
                    return `${to.owner} deposited ${amount} with you`;
                return `${payer} added ${amount} to what you hold for ${to.owner}`;
            }
            if (same(payer, me)) {
                return same(to.owner, me)
                    ? `Deposited with ${to.holder}`
                    : `Paid into what ${to.holder} holds for ${to.owner}`;
            }
            return same(payer, to.holder)
                ? `${to.holder} now holds ${amount} for you`
                : `${payer} added ${amount} to what ${to.holder} holds for you`;
        }

        // From an escrow into a balance. Its holder may have moved it, or
        // its owner: the record says only where it went.
        case "released": {
            const receiver = to.holder;
            if (same(receiver, me)) {
                if (same(from.holder, me)) {
                    return same(from.owner, me)
                        ? `${amount} you had set aside came back to your balance`
                        : `${amount} you held for ${from.owner} came back to your balance`;
                }
                return same(from.owner, me)
                    ? `Taken into your balance from ${from.holder}`
                    : `Received from what ${from.holder} held for ${from.owner}`;
            }
            if (same(from.holder, me)) {
                return same(receiver, from.owner)
                    ? `${amount} you held for ${from.owner} went to their balance`
                    : `${amount} you held for ${from.owner} went to ${receiver}`;
            }
            return same(receiver, from.holder)
                ? `${amount} that ${from.holder} held for you went to ${from.holder}'s own balance`
                : `${amount} that ${from.holder} held for you went to ${receiver}`;
        }

        // Between two escrows, of one holder or of two.
        case "moved": {
            // An app moving what it holds FOR ITSELF into what it holds
            // for the user is, to the user, the app now holding that
            // much for them: where it lay before is the app's business.
            if (
                same(from.holder, from.owner) &&
                same(to.holder, from.holder) &&
                same(to.owner, me) &&
                !same(from.holder, me)
            )
                return `${to.holder} now holds ${amount} for you`;
            const what =
                same(from.holder, me)
                    ? `${amount} you held for ${same(from.owner, me) ? "yourself" : from.owner}`
                    : `${amount} that ${from.holder} held for ${same(from.owner, me) ? "you" : from.owner}`;
            const whom = same(to.owner, me) ? "you" : to.owner;
            if (same(to.holder, from.holder)) {
                return same(to.owner, from.owner)
                    ? `${what} was moved between two escrows`
                    : `${what} is now held for ${whom}`;
            }
            return same(to.holder, me)
                ? `${what} is now held by you for ${same(to.owner, me) ? "yourself" : to.owner}`
                : `${what} is now held by ${to.holder} for ${whom}`;
        }
        default:
            return a.kind;
    }
}

export function describeActivity(a: ActivityLike, me: string): ActivityText {
    return { title: title(a, me), effect: EFFECT[a.effect] ?? "none" };
}
