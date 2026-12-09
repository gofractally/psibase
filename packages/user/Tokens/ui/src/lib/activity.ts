// A history entry in plain words, from the point of view of the user.
//
// An entry is worded from the kind of movement (the plugin's, which tells
// the issuer's taking apart from a party's own act) and the two places. A
// place is "holder held it for owner"; the same account twice is that
// account's own balance.
//
// What the entry did to the user's own balance is not worked out here:
// the plugin says (`effect`), from the same two places.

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
            return from.holder === me || from.owner === me
                ? "Burned"
                : `Burned by ${from.holder}`;

        // Out of an address by the token's issuer, using its right.
        case "taken":
            if (from.holder === from.owner) {
                return from.holder === me
                    ? "Taken by the issuer"
                    : `Taken from ${from.holder}`;
            }
            // Not from a balance: from what one account held for another,
            // or had sent it and it was waiting.
            if (from.holder === me)
                return `The issuer took ${amount} you held for ${from.owner}`;
            if (from.owner === me)
                return `The issuer took ${amount} that ${from.holder} held for you`;
            return `Taken from what ${from.holder} held for ${from.owner}`;

        case "transferred":
            return from.holder === me
                ? `Sent to ${to.holder}`
                : `Received from ${from.holder}`;

        // The issuer's own account of a movement in books it keeps: not
        // a movement the network made.
        case "reported":
            return from.holder === me
                ? `Sent to ${to.holder}, reported by the issuer's contract`
                : `Received from ${from.holder}, reported by the issuer's contract`;

        // Into a transfer that waits: its sender holds it for its
        // receiver. An entry says what happened, not how things stand
        // now: the transfer may since have been accepted, declined or
        // cancelled, and each of those has its own entry.
        case "credited": {
            const sender = to.holder;
            const receiver = to.owner;
            if (sender === me) return `Sent to ${receiver}, for them to accept`;
            if (receiver === me) return `${sender} sent this, for you to accept`;
            // Neither: it was paid out of an escrow the user is part of.
            const holder =
                from.holder === me
                    ? "you"
                    : from.holder === sender
                      ? "it"
                      : from.holder;
            const owner =
                from.owner === me
                    ? "you"
                    : from.owner === sender
                      ? "them"
                      : from.owner;
            return `${sender} sent ${receiver} ${amount} out of what ${holder} held for ${owner}, for them to accept`;
        }
        // Out of one, to its receiver.
        case "debited":
            return from.holder === me
                ? `${from.owner} accepted your transfer`
                : `Received from ${from.holder}`;
        // Out of one, back to its sender: the sender cancelled it or the
        // receiver declined it.
        case "returned":
            return from.holder === me
                ? `Transfer to ${from.owner} came back`
                : `Transfer from ${from.holder} went back`;

        // Into the fuel a network's resource service holds for an account,
        // which pays for that account's transactions. Who paid is known
        // when it came from a balance.
        case "fueled": {
            const payer = from.holder === from.owner ? from.holder : "";
            if (to.owner === me) {
                if (payer === me) return "Bought fuel";
                return payer
                    ? `${payer} gave you fuel`
                    : "Fuel was added for you";
            }
            if (payer === me) return `Bought fuel for ${to.owner}`;
            return payer
                ? `${payer} bought fuel for ${to.owner}`
                : `Fuel was added for ${to.owner}`;
        }
        // Out of it: the service took what waited there, all of it, into
        // the credit it charges the account's transactions to
        // (gofractally/psibase#2408). Nothing was spent by this: what each
        // transaction costs comes off the credit and moves no token.
        case "fuel-used":
            return from.owner === me
                ? `${to.holder} took your fuel into your credit with it`
                : `${to.holder} took the fuel of ${from.owner} into its credit`;
        // And back into it from the service: part of a price given back.
        case "fuel-returned":
            return to.owner === me
                ? `${to.holder} gave fuel back`
                : `${to.holder} gave fuel back to ${to.owner}`;

        // From a balance into an escrow. Only an account itself spends
        // its balance, so who paid is known.
        case "held": {
            const payer = from.holder;
            if (to.holder === me) {
                if (to.owner === me) return `You set aside ${amount} for yourself`;
                if (payer === me)
                    return `You set aside ${amount} as held for ${to.owner}`;
                if (payer === to.owner)
                    return `${to.owner} deposited ${amount} with you`;
                return `${payer} added ${amount} to what you hold for ${to.owner}`;
            }
            if (payer === me) {
                return to.owner === me
                    ? `Deposited with ${to.holder}`
                    : `Paid into what ${to.holder} holds for ${to.owner}`;
            }
            return payer === to.holder
                ? `${to.holder} now holds ${amount} for you`
                : `${payer} added ${amount} to what ${to.holder} holds for you`;
        }

        // From an escrow into a balance. Its holder may have moved it, or
        // its owner: the record says only where it went.
        case "released": {
            const receiver = to.holder;
            if (receiver === me) {
                if (from.holder === me) {
                    return from.owner === me
                        ? `${amount} you had set aside came back to your balance`
                        : `${amount} you held for ${from.owner} came back to your balance`;
                }
                return from.owner === me
                    ? `Taken into your balance from ${from.holder}`
                    : `Received from what ${from.holder} held for ${from.owner}`;
            }
            if (from.holder === me) {
                return receiver === from.owner
                    ? `${amount} you held for ${from.owner} went to their balance`
                    : `${amount} you held for ${from.owner} went to ${receiver}`;
            }
            return receiver === from.holder
                ? `${amount} that ${from.holder} held for you went to ${from.holder}'s own balance`
                : `${amount} that ${from.holder} held for you went to ${receiver}`;
        }

        // Between two escrows, of one holder or of two.
        case "moved": {
            // An app moving what it holds FOR ITSELF into what it holds
            // for the user is, to the user, the app now holding that
            // much for them: where it lay before is the app's business.
            if (
                from.holder === from.owner &&
                to.holder === from.holder &&
                to.owner === me &&
                from.holder !== me
            )
                return `${to.holder} now holds ${amount} for you`;
            const what =
                from.holder === me
                    ? `${amount} you held for ${from.owner === me ? "yourself" : from.owner}`
                    : `${amount} that ${from.holder} held for ${from.owner === me ? "you" : from.owner}`;
            const whom = to.owner === me ? "you" : to.owner;
            if (to.holder === from.holder) {
                return to.owner === from.owner
                    ? `${what} was moved between two escrows`
                    : `${what} is now held for ${whom}`;
            }
            return to.holder === me
                ? `${what} is now held by you for ${to.owner === me ? "yourself" : to.owner}`
                : `${what} is now held by ${to.holder} for ${whom}`;
        }
        default:
            return a.kind;
    }
}

export function describeActivity(a: ActivityLike, me: string): ActivityText {
    return { title: title(a, me), effect: EFFECT[a.effect] ?? "none" };
}
