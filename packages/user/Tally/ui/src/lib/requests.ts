import type { PayRequest } from "@/lib/graphql";

/** Still has something left to pay or book, and has not expired. */
export function isOpenRequest(r: PayRequest, nowSec: number): boolean {
    const rem = Number(r.remaining);
    const leftover = Number.isFinite(rem) ? rem > 0 : r.remaining !== "0";
    return leftover && (r.expiresAt === 0 || r.expiresAt >= nowSec);
}
