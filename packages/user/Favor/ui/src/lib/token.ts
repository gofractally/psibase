/**
 * How a token is named in the UI. Favor knows a token only by its id, so
 * that is all there is to show. Every place that names a token goes through
 * here, so a symbol can replace the id in one spot later.
 */
export function tokenLabel(tokenId: number): string {
    return `Token #${tokenId}`;
}

/** What to say while a token's precision is missing: it failed, or is still loading. */
export function tokenPrecisionMessage(tokenId: number, failed: boolean): string {
    return failed
        ? `Couldn't load precision for ${tokenLabel(tokenId)}.`
        : `${tokenLabel(tokenId)} precision is still loading.`;
}
