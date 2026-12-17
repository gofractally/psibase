import { useState } from "react";

import { iconAddress } from "@/lib/host";
import { tokenInitial } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";

interface Props {
    tokenId: number;
    /** The text of the icon's content id (`TokenInfo.icon`); empty or absent for none. */
    icon?: string;
    className?: string;
}

/**
 * A token's icon, loaded from the Files app by its content id, through
 * this page's own host (`iconAddress`). Without one (or if it does
 * not load): a disc in the token's own colour with the first letter of
 * its name (of what its issuer named it), or its
 * number if it has neither.
 */
export const TokenIcon = ({ tokenId, icon, className }: Props) => {
    const [failed, setFailed] = useState<string | null>(null);
    const base = cn(
        "flex size-9 shrink-0 items-center justify-center rounded-full",
        className,
    );

    if (icon && icon !== failed) {
        return (
            <img
                src={iconAddress(icon)}
                alt=""
                data-testid="token-icon-image"
                onError={() => setFailed(icon)}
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
            {tokenInitial(tokenId) || tokenId}
        </span>
    );
};
