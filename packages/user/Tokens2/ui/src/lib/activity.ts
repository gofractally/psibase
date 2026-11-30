// A history entry in plain words, from the point of view of the user.
//
// The ledger records where funds went, not who moved them, and the
// wording follows that. The accounts of an entry, as the plugin names
// them:
//   transferred, credited, debited, returned: `account` sent,
//     `counterparty` receives;
//   held: `account` paid, `custodian` holds it for `counterparty`;
//   released: `account` received what `custodian` held for `counterparty`;
//   moved: what `custodian` held for `account` it now holds for
//     `counterparty`;
//   the rest: the one account, with no counterparty.
// What the entry did to the user's own balance is not worked out here:
// the plugin says (`effect`), from where the funds were and went.

import { formatAmount } from "./decimal";

export type ActivityLike = {
    kind: string;
    account: string;
    counterparty: string;
    custodian: string;
    effect: "neither" | "incoming" | "outgoing";
    /** The wording of held, released and moved names the amount. */
    amount: string;
};

export type ActivityText = {
    title: string;
    /** What it did to the user's own balance. */
    effect: "in" | "out" | "none";
};

const EFFECT = { incoming: "in", outgoing: "out", neither: "none" } as const;

function title(a: ActivityLike, me: string): string {
    // In the two-party kinds, whether the user is the one who sent.
    const iAmFirst = a.account === me;
    const them = (iAmFirst ? a.counterparty : a.account) || "someone";
    const amount = formatAmount(a.amount);
    const holder = a.custodian || "someone";
    const iHold = a.custodian === me;

    switch (a.kind) {
        case "minted":
            return "Minted";
        case "burned":
            return "Burned";
        case "recalled":
            // With a second account the tokens were not in a balance:
            // the first held them for the second, or had sent them and
            // they were waiting.
            return iAmFirst ? "Recalled by issuer" : `Recalled from ${a.account}`;
        case "transferred":
            return iAmFirst ? `Sent to ${them}` : `Received from ${them}`;
        case "credited":
            // An entry says what happened, not how things stand now: the
            // transfer may since have been accepted, declined or cancelled,
            // and each of those has its own entry.
            return iAmFirst
                ? `Sent to ${them}, for them to accept`
                : `${them} sent this, for you to accept`;
        case "debited":
            return iAmFirst
                ? `${them} accepted your transfer`
                : `Received from ${them}`;
        // A transfer that waited went back to its sender: the sender
        // cancelled it or the receiver declined it.
        case "returned":
            return iAmFirst
                ? `Transfer to ${them} came back`
                : `Transfer from ${them} went back`;

        // From a balance into an escrow: `account` paid.
        case "held": {
            const payer = a.account;
            const owner = a.counterparty;
            if (iHold) {
                if (payer === me) return `You set aside ${amount} as held for ${owner}`;
                if (payer === owner) return `${owner} deposited ${amount} with you`;
                return `${payer} added ${amount} to what you hold for ${owner}`;
            }
            if (payer === me) {
                return owner === me
                    ? `Deposited with ${holder}`
                    : `Paid into what ${holder} holds for ${owner}`;
            }
            return payer === a.custodian
                ? `${holder} now holds ${amount} for you`
                : `${payer} added ${amount} to what ${holder} holds for you`;
        }

        // From an escrow into a balance: `account` received.
        case "released": {
            const receiver = a.account;
            const owner = a.counterparty;
            if (iHold) {
                if (receiver === me) return `You took back ${amount} you held for ${owner}`;
                if (receiver === owner) return `${amount} you held for ${owner} went to their balance`;
                return `${amount} you held for ${owner} went to ${receiver}`;
            }
            if (receiver === me) {
                return owner === me
                    ? `From what ${holder} held for you`
                    : `Received from what ${holder} held for ${owner}`;
            }
            return receiver === a.custodian
                ? `${holder} took back ${amount} it held for you`
                : `${amount} that ${holder} held for you went to ${receiver}`;
        }

        // Between two escrows: an exchange filling a trade.
        case "moved": {
            const before = a.account;
            const after = a.counterparty;
            if (iHold) {
                return before === after
                    ? `You moved ${amount} between what you hold for ${after}`
                    : `You moved ${amount} you held for ${before} to what you hold for ${after}`;
            }
            if (after === me) return `${holder} moved ${amount} into what it holds for you`;
            return `${amount} that ${holder} held for you is now held for ${after}`;
        }
        default:
            return a.kind;
    }
}

export function describeActivity(a: ActivityLike, me: string): ActivityText {
    return { title: title(a, me), effect: EFFECT[a.effect] ?? "none" };
}
