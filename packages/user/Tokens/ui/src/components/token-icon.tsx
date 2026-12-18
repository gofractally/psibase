import { useState } from "react";

import { iconAddress } from "@/lib/host";
import { tokenInitial } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";

interface Props {
    tokenId: number;
    /** The text of the icon's content id (`TokenInfo.icon`); empty or absent for none. */
    icon?: string;
    /**
     * THE USER HAS ACCEPTED THE TOKEN, OR ISSUES IT (`iconShownFor`): only
     * then is its image asked for. Anybody can send anybody a token, and
     * its icon is whatever file its issuer chose: of a token that merely
     * waits to be accepted, or that a link names, nothing is fetched and
     * the lettered disc is drawn.
     */
    accepted: boolean;
    className?: string;
}

/**
 * The image's own width and height, in CSS pixels: the box is this (or
 * what `className` says) whatever the file's own pixel size is.
 */
export const ICON_BOX = 36;

/**
 * A token's icon, loaded from the Files app by its content id, through
 * this page's own host (`iconAddress`). Without one (or if it does
 * not load, or the user has not accepted the token): a disc in the
 * token's own colour with the first letter of its name (of what its
 * issuer named it), or its number if it has neither.
 */
export const TokenIcon = ({ tokenId, icon, accepted, className }: Props) => {
    const [failed, setFailed] = useState<string | null>(null);
    const base = cn(
        "flex size-9 shrink-0 items-center justify-center rounded-full",
        className,
    );

    if (accepted && icon && icon !== failed) {
        return (
            <img
                src={iconAddress(icon)}
                alt=""
                width={ICON_BOX}
                height={ICON_BOX}
                decoding="async"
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
