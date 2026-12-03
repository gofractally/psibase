// The shapes the page's own forms are written for. What the page DRAWS as
// the wallet has the client plugin's types (./plugin.ts); these are what
// the legacy write forms read (a token's places, a balance to check an
// amount against) and what the legacy plugin answers about standing
// permissions, which is checked before it is shown.
import { z } from "zod";

export type TokenInfo = {
    id: number;
    precision: number;
    /** The token's symbol ("cfe"); empty if it has none. */
    symbol: string;
    unrecallable: boolean;
    issued: string;
    burned: string;
    maxIssued: string;
    iconHash: string;
};

export type OwnedToken = { token: TokenInfo; ownershipPending: boolean };

/**
 * What the user does with deposits of a token to their balance: they wait
 * to be accepted (ask, the default), they land (accept), or they fail
 * (reject).
 */
export type TokenState = "ask" | "accept" | "reject";

export type Balance = {
    tokenId: number;
    /** What the user can spend. */
    amount: string;
    /** The total others hold that the user could withdraw. */
    heldForMe: string;
    /** The total the user holds for others. */
    heldForOthers: string;
    state: TokenState;
};

/** A transfer that waits: `creditor` sent it, `debitor` has not accepted it. */
export type PendingTransfer = {
    tokenId: number;
    creditor: string;
    debitor: string;
    amount: string;
    memo: string;
    tag: string;
};

/** Tokens `custodian` holds for `account`. */
export type Held = {
    custodian: string;
    account: string;
    tokenId: number;
    amount: string;
    /** The type of the escrow: 2 is fuel. */
    kind: number;
    /** Which of several escrows this is; empty for the one without a tag. */
    tag: string;
    /** The account may take these back itself. */
    withdrawable: boolean;
    /** They leave only all at once. */
    wholeOnly: boolean;
};

/** What a custodian would take from the user and holds for them. */
export type Custody = {
    takesDeposits: boolean;
    withdrawable: boolean;
    wholeOnly: boolean;
    /** There is a holding there already; it may be empty. */
    opened: boolean;
    held: string;
};

/** The raw rows the write forms check against (see `forForms` in ./store.ts). */
export type Wallet = {
    user: string;
    tokens: TokenInfo[];
    balances: Balance[];
    /** Transfers that wait, either way. */
    pending: PendingTransfer[];
    /** What others hold for the user, other than waiting transfers. */
    heldForMe: Held[];
};

// What the user lets an app take without being asked each time
// (the legacy plugin's `standing` interface).
export const zStandingPayment = z.object({
    at: z.union([z.number(), z.bigint()]).transform((at) => Number(at)),
    amount: z.string(),
    memo: z.string(),
});

export const zStandingPermission = z.object({
    app: z.string(),
    tokenId: z.number(),
    symbol: z.string(),
    precision: z.number(),
    each: z.string(),
    total: z.string(),
    days: z.number(),
    taken: z.string(),
    left: z.string(),
    since: z.union([z.number(), z.bigint()]).transform((at) => Number(at)),
    payments: z.array(zStandingPayment),
});

export type StandingPermission = z.infer<typeof zStandingPermission>;
