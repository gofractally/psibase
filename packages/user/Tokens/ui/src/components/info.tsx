import { Info as InfoIcon } from "lucide-react";
import type { ReactNode } from "react";

import { tokenIssuerName, tokenName } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@shared/shadcn/ui/popover";

/**
 * THE (i): a small button beside a word that opens a short explanation.
 * The one way this app explains a term: the page itself stays in plain
 * words, and what a curious person may want to know is one press away.
 */
export const Info = ({
    about,
    children,
    className,
}: {
    /** What is explained, for a screen reader: "About fees". */
    about: string;
    children: ReactNode;
    className?: string;
}) => (
    <Popover>
        <PopoverTrigger asChild>
            <button
                type="button"
                aria-label={about}
                data-testid="info"
                // (A press on the (i) is not a press on the row it is in.)
                onClick={(event) => event.stopPropagation()}
                className={cn(
                    "text-muted-foreground hover:text-foreground focus-visible:ring-ring inline-flex size-5 shrink-0 items-center justify-center rounded-full align-middle focus-visible:outline-none focus-visible:ring-2",
                    className,
                )}
            >
                <InfoIcon aria-hidden className="size-3.5" />
            </button>
        </PopoverTrigger>
        <PopoverContent
            data-testid="info-text"
            className="w-64 text-sm font-normal leading-snug"
            onClick={(event) => event.stopPropagation()}
        >
            {children}
        </PopoverContent>
    </Popover>
);

/**
 * A TOKEN'S NAME, as every screen shows it: what the plugin calls it,
 * and where that is a symbol of this network an (i) that shows the
 * issuer's own name of the token ("bridge.open.PSI").
 */
export const TokenName = ({
    tokenId,
    name,
    className,
}: {
    tokenId: number;
    /** The name, where the plugin gave it with the row; else looked up. */
    name?: string;
    className?: string;
}) => {
    const shown = name ?? tokenName(tokenId);
    return (
        <span className={cn("inline-flex items-center gap-1", className)}>
            <span data-testid="token-name">{shown}</span>
            <TokenNote tokenId={tokenId} name={shown} />
        </span>
    );
};

/** The (i) beside a token called by a symbol; nothing beside any other. */
export const TokenNote = ({
    tokenId,
    name,
}: {
    tokenId: number;
    name: string;
}) => {
    const issuerName = tokenIssuerName(tokenId);
    if (!issuerName) return null;
    return (
        <Info about={`About ${name}`}>
            <span data-testid="token-issuer-name">
                <b>{name}</b> is the short name registered on this network for
                the token its issuer calls <b>{issuerName}</b>.
            </span>
        </Info>
    );
};
