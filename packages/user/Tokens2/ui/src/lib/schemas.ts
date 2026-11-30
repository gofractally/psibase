// What the plugin returns, checked before it is shown.
import { z } from "zod";

export const zTokenInfo = z.object({
    id: z.number().int(),
    precision: z.number().int(),
    untransferable: z.boolean(),
    unrecallable: z.boolean(),
    policyLocked: z.boolean(),
    issued: z.string(),
    burned: z.string(),
    maxIssued: z.string(),
    policy: z.string(),
    policyOverrides: z.boolean(),
    iconHash: z.string(),
});

export const zOwnedToken = z.object({
    token: zTokenInfo,
    ownershipPending: z.boolean(),
});

const zBalance = z.object({ tokenId: z.number().int(), amount: z.string() });

const zPendingTransfer = z.object({
    tokenId: z.number().int(),
    creditor: z.string(),
    debitor: z.string(),
    amount: z.string(),
});

/** Tokens `custodian` holds for `account`. */
const zHeld = z.object({
    custodian: z.string(),
    account: z.string(),
    tokenId: z.number().int(),
    amount: z.string(),
});

export const zWallet = z.object({
    user: z.string(),
    block: z.number().int(),
    sysToken: z.number().int(),
    tokens: zTokenInfo.array(),
    balances: zBalance.array(),
    pending: zPendingTransfer.array(),
    keepZero: z.boolean(),
    tokenSettings: z
        .object({
            tokenId: z.number().int(),
            autoAccept: z.boolean(),
            keepZero: z.boolean(),
        })
        .array(),
    /**
     * The tokens whose terms the user has agreed to. A plugin's list of
     * numbers arrives as a typed array, not an array: it is made one here.
     */
    agreed: z
        .custom<ArrayLike<number>>(
            (value) => Array.isArray(value) || value instanceof Uint32Array,
        )
        .transform((value) => Array.from(value)),
    /** What others hold for the user. */
    heldForMe: zHeld.array(),
    /** What the user, as a custodian, holds for others. */
    holding: zHeld.array(),
});

/** `state` is opaque: it goes back to the plugin as it came. */
export const zLiveView = z.object({
    state: z.custom<Uint8Array>((value) => value != null),
    wallet: zWallet,
    restart: z.boolean(),
});

export const zActivity = z.object({
    cursor: z.string(),
    kind: z.string(),
    tokenId: z.number().int(),
    account: z.string(),
    counterparty: z.string(),
    amount: z.string(),
    memo: z.string(),
    time: z.string(),
});

export const zActivityPage = z.object({
    items: zActivity.array(),
    next: z.string(),
});

export type TokenInfo = z.infer<typeof zTokenInfo>;
export type OwnedToken = z.infer<typeof zOwnedToken>;
export type Wallet = z.infer<typeof zWallet>;
export type PendingTransfer = z.infer<typeof zPendingTransfer>;
export type Held = z.infer<typeof zHeld>;
export type Activity = z.infer<typeof zActivity>;
export type ActivityPage = z.infer<typeof zActivityPage>;
