// What the plugin returns, checked before it is shown.
import { z } from "zod";

import { tagOf } from "./addresses";
import { iconOf } from "./host";

/**
 * A TAG, as the plugin writes one (a bare number up to 2^53 - 1, else its
 * decimal digits in a string) and as the page holds it: its decimal
 * digits, "0" for none (lib/addresses.ts). Never a float.
 */
export const zTag = z.union([z.number(), z.string(), z.bigint()]).transform((written, ctx) => {
    const tag = tagOf(written);
    if (tag === undefined) {
        ctx.addIssue({ code: z.ZodIssueCode.custom, message: "not a tag" });
        return z.NEVER;
    }
    return tag;
});

/**
 * A TOKEN'S ICON, as the plugin writes it (the 36 bytes of the image's
 * content id, in hex; empty for none) and as the page holds it: the
 * content id's text, which is the image's name in the Files app
 * (lib/host.ts, `iconAddress`); empty for none.
 */
export const zIcon = z.string().default("").transform(iconOf);

export const zTokenInfo = z.object({
    id: z.number().int(),
    precision: z.number().int(),
    /** What its issuer named it ("gold"); empty for none. */
    name: z.string().default(""),
    /**
     * WHAT THE TOKEN IS CALLED, as the plugin gives it ("psi", "alice.gold";
     * "alice.#7" while its issuer has not named it). A page shows this
     * as it is and decides nothing.
     */
    label: z.string().default(""),
    /** The token's issuer: the account that created it, for good. */
    issuer: z.string(),
    /** The issuer gave up taking it from holders. */
    unrecallable: z.boolean(),
    /** The issuer gave up freezing addresses. */
    unfreezable: z.boolean(),
    /** The issuer chooses who may accept the token. */
    approvesHolders: z.boolean(),
    /** The issuer gave up choosing its holders, for good. */
    openToAll: z.boolean(),
    /** The issuer may read every balance and transfer of the token. */
    issuerSeesAll: z.boolean(),
    /**
     * The token keeps a record of every transfer of it for its issuer
     * (only a token whose issuer sees all can): the issuer turns it on
     * and off, and it lists the transfers made while it is on.
     */
    keepsHistory: z.boolean(),
    /** The issuer gave up cancelling the issuance. */
    uncancellable: z.boolean().default(false),
    /**
     * Issuer overrides, as bits (1 transfers, 2 who may hold it, 4
     * set-up, 8 balances): the groups of the token's actions routed to
     * its issuer's contract now, and those it may still come to route.
     */
    proxies: z.number().int().default(0),
    mayProxy: z.number().int().default(0),
    /**
     * 0, or the issuance is cancelled and this is the time (seconds
     * since 1970) from which anyone may remove what is left of it.
     */
    cancelled: z.number().int().default(0),
    issued: z.string(),
    /** What was destroyed: the amount at the token's retired address. */
    retired: z.string(),
    maxIssued: z.string(),
    /**
     * The token's icon: the text of its image's content id, which is the
     * image's name in the Files app (`iconAddress`); empty for none. Read
     * from what the plugin writes by `zIcon`, and by nothing else.
     */
    icon: zIcon,
});

/** What a token's issuer recorded for an account before it accepts the token. */
export const zHolderStanding = z.enum(["none", "approved", "rejected"]);

/** Where the signed-in user stands with one token. */
export const zAcceptance = z.object({
    token: zTokenInfo,
    /** The user has accepted the token: it has a balance of it. */
    accepted: z.boolean(),
    standing: zHolderStanding,
    /** Not accepted, and rejected by the issuer: accepting would fail. */
    refused: z.boolean(),
});

/** A page of a token's holders, as its issuer reads them. */
export const zHolderPage = z.object({
    holders: z
        .object({
            account: z.string(),
            amount: z.string(),
            frozen: z.boolean(),
        })
        .array(),
    /** Pass as `after` for the next page; empty at the end. */
    next: z.string(),
});

/**
 * What the user does with deposits of a token to their balance: they wait
 * to be accepted (ask, the default), they land (accept), or they fail
 * (reject).
 */
export const zTokenState = z.enum(["ask", "accept", "reject"]);

export const zBalance = z.object({
    tokenId: z.number().int(),
    /** What the user can spend. */
    amount: z.string(),
    /** The total others hold that the user could withdraw. */
    heldForMe: z.string(),
    /** The total the user holds for others. */
    heldForOthers: z.string(),
    state: zTokenState,
    /** The token's issuer has frozen the user's balance. */
    frozen: z.boolean(),
    /**
     * The user has accepted the token: it has a balance of it, which may
     * be empty. False where something only waits or is held for the user.
     */
    accepted: z.boolean(),
});

/** A transfer that waits: `creditor` sent it, `debitor` has not accepted it. */
export const zPendingTransfer = z.object({
    tokenId: z.number().int(),
    creditor: z.string(),
    debitor: z.string(),
    amount: z.string(),
    /** What the sender said it is for; read from the history. */
    memo: z.string(),
    /** Which transfer this is. */
    tag: zTag,
    /** The token's issuer has frozen it: nobody moves it until unfrozen. */
    frozen: z.boolean(),
    /**
     * THE PLUGIN'S PENDING STATE: it is in a transaction the wallet sent
     * ("Accept all") and has not left the plugin's picture yet. Nothing
     * is offered on it meanwhile. (Not said: no.)
     */
    settling: z.boolean().default(false),
});

/** Tokens `custodian` holds for `account`. */
export const zHeld = z.object({
    custodian: z.string(),
    account: z.string(),
    tokenId: z.number().int(),
    amount: z.string(),
    /** The kind of the escrow: whatever its custodian means by it. */
    kind: z.number().int(),
    /** Which of several escrows this is; "0" for the one without a tag. */
    tag: zTag,
    /** The account may take these back itself. */
    withdrawable: z.boolean(),
    /** They leave only all at once. */
    wholeOnly: z.boolean(),
    /** The token's issuer has frozen it. */
    frozen: z.boolean(),
    /**
     * Fuel only, once the billing service has said (lib/wallet.ts,
     * `withFuelCredit`): of `amount`, the account's credit with the billing
     * service, and what waits in the escrow to be taken into it.
     */
    credit: z.string().optional(),
    waiting: z.string().optional(),
});

/**
 * What an account has to spend on resources, as the billing service's
 * plugin says it (`virtual-server:plugin/billing.fuel`): its credit with
 * the service and what waits in its fuel escrow.
 */
export const zFuel = z
    .object({
        token: z.number().int(),
        total: z.string(),
        credit: z.string(),
        waiting: z.string(),
        billingEvents: z.number().int(),
    })
    .nullable();
export type Fuel = z.infer<typeof zFuel>;

/** What a custodian would take from the user and holds for them. */
export const zCustody = z.object({
    takesDeposits: z.boolean(),
    withdrawable: z.boolean(),
    wholeOnly: z.boolean(),
    /** There is a holding there already; it may be empty. */
    opened: z.boolean(),
    /** The token's issuer has frozen it: nothing goes in or out. */
    frozen: z.boolean(),
    held: z.string(),
});

/** Where funds are: `trustee` holds them for `beneficiary`. */
export const zAddress = z.object({
    trustee: z.string(),
    beneficiary: z.string(),
    kind: z.number().int(),
    /** Its decimal digits; "0" for none. */
    tag: zTag,
});

/** What is at an address of a token. */
export const zAddressState = z.object({
    amount: z.string(),
    exists: z.boolean(),
    frozen: z.boolean(),
});

/** An address's terms, each as a plain yes or no. */
export const zEscrowTerms = z.object({
    trusteeWithdraws: z.boolean(),
    beneficiaryWithdraws: z.boolean(),
    /** Somebody other than its two accounts may deposit. */
    strangersDeposit: z.boolean(),
    keptAtZero: z.boolean(),
    allOrNothing: z.boolean(),
});

/**
 * One row of a token as its trustee and its beneficiary read it: an own
 * balance, an escrow, or a payment that waits (kind 1).
 */
export const zAddressRow = z.object({
    tokenId: z.number().int(),
    trustee: z.string(),
    beneficiary: z.string(),
    kind: z.number().int(),
    tag: zTag,
    amount: z.string(),
    terms: zEscrowTerms,
    frozen: z.boolean(),
    trusteeProves: z.boolean(),
    beneficiaryProves: z.boolean(),
    /** For a payment that waits: what its sender said. */
    memo: z.string(),
});

/** A page of the user's rows of one token, from both of its lists. */
export const zAddressPage = z.object({
    rows: zAddressRow.array(),
    /** Where each list goes on; nothing: it was read to its end. */
    nextMine: z.string().nullish(),
    nextHeld: z.string().nullish(),
    block: z.number().int(),
});

export const zActivity = z.object({
    cursor: z.string(),
    kind: z.string(),
    tokenId: z.number().int(),
    /**
     * Where the funds were: `fromHolder` held them for `fromOwner` (the
     * same account twice is its own balance), and where they went.
     */
    fromHolder: z.string(),
    fromOwner: z.string(),
    fromKind: z.number().int(),
    toHolder: z.string(),
    toOwner: z.string(),
    toKind: z.number().int(),
    /** What it did to the user's own balance. */
    effect: z.enum(["neither", "incoming", "outgoing"]),
    amount: z.string(),
    /** What whoever made this movement said. */
    memo: z.string(),
    /** The tag of the waiting transfer it sent or ended; else "0". */
    waitingTag: zTag,
    /**
     * For an entry that ended a waiting transfer: what its sender said
     * when it was sent. Empty otherwise.
     */
    sentMemo: z.string(),
    /** Whose act it was. */
    by: z.string(),
    time: z.string(),
});

export const zActivityPage = z.object({
    items: zActivity.array(),
    next: z.string(),
    /** The block the page was read at: the history is complete up to it. */
    block: z.number(),
});

export type TokenInfo = z.infer<typeof zTokenInfo>;
export type HolderStanding = z.infer<typeof zHolderStanding>;
export type Acceptance = z.infer<typeof zAcceptance>;
export type HolderPage = z.infer<typeof zHolderPage>;
/**
 * THE WALLET AS THE PAGE HOLDS IT: put together from the plugin's tables
 * (hooks/use-live-wallet.ts, lib/groups.ts), each row checked where it is
 * read. A type and no parser: nothing arrives in this shape.
 */
export type Wallet = {
    user: string;
    block: number;
    /** The block the view was read at. */
    since: number;
    /** Movements naming the user that the view has taken since then. */
    moves: number;
    tokens: TokenInfo[];
    balances: Balance[];
    /** Transfers that wait, either way. */
    pending: PendingTransfer[];
    /** What others hold for the user, other than waiting transfers. */
    heldForMe: Held[];
    /**
     * Whether the user has more of each list than is here: the wallet
     * holds the first hundred rows of each, and counts nothing past them.
     */
    moreBalances: boolean;
    morePending: boolean;
    moreHeld: boolean;
};
export type Balance = z.infer<typeof zBalance>;
export type TokenState = z.infer<typeof zTokenState>;
export type PendingTransfer = z.infer<typeof zPendingTransfer>;
export type Held = z.infer<typeof zHeld>;
export type Custody = z.infer<typeof zCustody>;
export type Address = z.infer<typeof zAddress>;
export type AddressState = z.infer<typeof zAddressState>;
export type EscrowTerms = z.infer<typeof zEscrowTerms>;
export type AddressRow = z.infer<typeof zAddressRow>;
export type AddressPage = z.infer<typeof zAddressPage>;
export type Activity = z.infer<typeof zActivity>;
export type ActivityPage = z.infer<typeof zActivityPage>;

// What the user lets an app take without being asked each time
// (the plugin's `standing` interface).
export const zStandingPayment = z.object({
    at: z.union([z.number(), z.bigint()]).transform((at) => Number(at)),
    amount: z.string(),
    memo: z.string(),
});

export const zStandingPermission = z.object({
    app: z.string(),
    tokenId: z.number(),
    /** What the token is called, as the plugin says it. */
    token: z.string().default(""),
    each: z.string(),
    total: z.string(),
    days: z.number(),
    taken: z.string(),
    left: z.string(),
    since: z.union([z.number(), z.bigint()]).transform((at) => Number(at)),
    payments: z.array(zStandingPayment),
});

export type StandingPermission = z.infer<typeof zStandingPermission>;
