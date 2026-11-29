import { useMemo } from "react";

import { useTokenPrecisionMap } from "@/hooks/use-favor-data";
import { tokenLabel } from "@/lib/token";

/**
 * What a list of tokens needs to be shown: the name and the precision. Use
 * this when several tokens appear at once, such as a table of quotes.
 */
export function useTokenDisplayMap(tokenIds: number[]) {
    const { precision, pending, failed } = useTokenPrecisionMap(tokenIds);
    return useMemo(
        () => ({
            labelOf: tokenLabel,
            /** Undefined until the precision loads, or if it failed. */
            precisionOf: (tokenId: number) => precision.get(tokenId),
            pending,
            failed,
        }),
        [precision, pending, failed],
    );
}

/**
 * The same for one token. Pass `undefined` (or 0) when none is chosen: the
 * label is empty and nothing is fetched.
 */
export function useTokenDisplay(tokenId: number | undefined) {
    const id = tokenId !== undefined && tokenId > 0 ? tokenId : undefined;
    const { precisionOf, pending, failed } = useTokenDisplayMap(
        id === undefined ? [] : [id],
    );
    return {
        label: id === undefined ? "" : tokenLabel(id),
        precision: id === undefined ? undefined : precisionOf(id),
        pending: id !== undefined && pending.has(id),
        failed: id !== undefined && failed.has(id),
    };
}
