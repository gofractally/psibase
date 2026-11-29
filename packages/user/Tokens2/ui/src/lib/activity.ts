// A history entry in plain words, from the point of view of the user.
//
// `account` is the first account of the event and `counterparty` the
// second, as the service names them: (from, to) for a transfer,
// (creditor, debitor) for everything about a transfer that waits to be
// accepted, (custodian, account held for) for tokens held and released,
// and the one account, with no counterparty, for the rest.

import { formatAmount } from "./decimal";

export type ActivityLike = {
    kind: string;
    account: string;
    counterparty: string;
    /** The wording of held and released names the amount. */
    amount: string;
};

export type ActivityText = {
    title: string;
    /** What it did to the user's own balance. */
    effect: "in" | "out" | "none";
};

export function describeActivity(a: ActivityLike, me: string): ActivityText {
    // In the two-party kinds, whether the user is the one who sent.
    const iAmFirst = a.account === me;
    const other = iAmFirst ? a.counterparty : a.account;
    const them = other || "someone";
    const amount = formatAmount(a.amount);

    switch (a.kind) {
        case "minted":
            return { title: "Minted", effect: "in" };
        case "burned":
            return { title: "Burned", effect: "out" };
        case "recalled":
            // With a second account the tokens were not in a balance:
            // the first held them for the second, or had sent them and
            // they were waiting. Nobody's balance moves.
            return iAmFirst
                ? {
                      title: "Recalled by issuer",
                      effect: a.counterparty ? "none" : "out",
                  }
                : { title: `Recalled from ${a.account}`, effect: "none" };
        case "transferred":
            return iAmFirst
                ? { title: `Sent to ${them}`, effect: "out" }
                : { title: `Received from ${them}`, effect: "in" };
        case "credited":
            // An entry says what happened, not how things stand now: the
            // transfer may since have been accepted, declined or cancelled,
            // and each of those has its own entry.
            return iAmFirst
                ? { title: `Sent to ${them}, for them to accept`, effect: "out" }
                : {
                      title: `${them} sent this, for you to accept`,
                      effect: "none",
                  };
        case "debited":
            return iAmFirst
                ? { title: `${them} accepted your transfer`, effect: "none" }
                : { title: `Received from ${them}`, effect: "in" };
        case "uncredited":
            return iAmFirst
                ? { title: `Cancelled transfer to ${them}`, effect: "in" }
                : { title: `${them} cancelled a transfer`, effect: "none" };
        case "rejected":
            return iAmFirst
                ? { title: `${them} declined your transfer`, effect: "in" }
                : { title: `Declined transfer from ${them}`, effect: "none" };
        // Held and released: the first account is the custodian. Only
        // the custodian's own balance moves; the depositor is told.
        case "held":
            return iAmFirst
                ? {
                      title: `You set aside ${amount} as held for ${them}`,
                      effect: "out",
                  }
                : {
                      title: `${them} now holds ${amount} for you`,
                      effect: "none",
                  };
        case "released":
            return iAmFirst
                ? {
                      title: `You released ${amount} you held for ${them}`,
                      effect: "in",
                  }
                : {
                      title: `${them} released ${amount} it held for you`,
                      effect: "none",
                  };
        default:
            return { title: a.kind, effect: "none" };
    }
}
