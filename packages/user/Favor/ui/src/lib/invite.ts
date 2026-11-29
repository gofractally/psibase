import { z } from "zod";

import { supervisor } from "@shared/lib/supervisor";

const TOKEN_KEY = (id: number) => `favor.invite.token.${id}`;
const RECIPROCAL_KEY = "favor.invite.reciprocal";


/**
 * What an invite gave you: a line (limit may be 0 when it is only a deposit)
 * and/or a debt the inviter now owes you. Used to prefill "line them back".
 */
export type PendingReciprocal = {
    inviter: string;
    assetId: number;
    limit: string;
    depleteOnDebit: boolean;
    /** What the inviter now owes you. `"0"` when the invite had no deposit. */
    deposit: string;
};

const zPendingReciprocal = z.object({
    inviter: z.string().min(1),
    assetId: z.number().int().nonnegative(),
    limit: z.string().min(1),
    depleteOnDebit: z.boolean(),
    deposit: z.string().default("0"),
});

/** True for a decimal string above zero. */
export function isPositiveAmount(amount: string | undefined): boolean {
    return Number(amount || "0") > 0;
}

export function inviteClaimUrl(token: string): string {
    return new URL(
        `/invite?token=${encodeURIComponent(token)}`,
        window.location.origin,
    ).href;
}

export function rememberInviteToken(id: number, token: string) {
    try {
        localStorage.setItem(TOKEN_KEY(id), token);
    } catch {
        // private mode / quota
    }
}

export function recalledInviteToken(id: number): string | undefined {
    try {
        return localStorage.getItem(TOKEN_KEY(id)) ?? undefined;
    } catch {
        return undefined;
    }
}

export function forgetInviteToken(id: number) {
    try {
        localStorage.removeItem(TOKEN_KEY(id));
    } catch {
        // ignore
    }
}

export async function importInviteToken(token: string): Promise<number> {
    return z.number().int().parse(
        await supervisor.functionCall({
            service: "invite",
            intf: "invitee",
            method: "importInviteToken",
            params: [token],
        }),
    );
}

export async function rejectActiveInvite() {
    await supervisor.functionCall({
        service: "invite",
        intf: "invitee",
        method: "rejectActiveInvite",
        params: [],
    });
}

export function rememberPendingReciprocal(terms: PendingReciprocal) {
    try {
        sessionStorage.setItem(RECIPROCAL_KEY, JSON.stringify(terms));
    } catch {
        // private mode / quota
    }
}

export function peekPendingReciprocal(): PendingReciprocal | null {
    try {
        const raw = sessionStorage.getItem(RECIPROCAL_KEY);
        if (!raw) return null;
        const parsed = zPendingReciprocal.safeParse(JSON.parse(raw));
        return parsed.success ? parsed.data : null;
    } catch {
        return null;
    }
}

export function forgetPendingReciprocal() {
    try {
        sessionStorage.removeItem(RECIPROCAL_KEY);
    } catch {
        // ignore
    }
}

