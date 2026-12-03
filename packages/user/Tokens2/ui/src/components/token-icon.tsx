import { useState } from "react";

import { tokenSymbol } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";

interface Props {
    tokenId: number;
    /** The token's symbol where the row says it; otherwise as the page last read it. */
    symbol?: string;
    /** Hex sha-256 of the icon; empty or absent for none. */
    iconHash?: string;
    className?: string;
}

/**
 * A token's icon, from this app's own site. Without one (or if it does
 * not load): a disc in the token's own colour with the first letter of
 * its symbol, or its number if it has no symbol.
 */
export const TokenIcon = ({ tokenId, symbol, iconHash, className }: Props) => {
    const [failed, setFailed] = useState<string | null>(null);
    const base = cn(
        "flex size-9 shrink-0 items-center justify-center rounded-full",
        className,
    );

    if (iconHash && iconHash !== failed) {
        return (
            <img
                // The query only gives each version of the icon its own
                // address, so a replaced image is not shown from cache.
                src={`/icon/${tokenId}?v=${iconHash}`}
                alt=""
                onError={() => setFailed(iconHash)}
                className={cn(base, "object-cover")}
            />
        );
    }

    const hue = (tokenId * 137) % 360;
    return (
        <span
            aria-hidden
            className={cn(base, "text-xs font-semibold text-white")}
            style={{ backgroundColor: `hsl(${hue} 55% 40%)` }}
        >
            {(symbol ?? tokenSymbol(tokenId)).charAt(0).toUpperCase() ||
                tokenId}
        </span>
    );
};
