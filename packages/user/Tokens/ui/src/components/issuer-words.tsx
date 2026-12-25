import { cn } from "@shared/lib/utils";

/**
 * WHAT A TOKEN'S ISSUER SAYS OF IT (the token service's `describe`, as
 * the wallet's plugin answers it: `tokenWords`, and a row of
 * `tokenList`): a display name and a description.
 *
 * THEY ARE THE ISSUER'S WORDS, NOT THE TOKEN'S NAME. They are drawn as
 * quiet text BESIDE or under the token's unique name, the display name
 * in quotation marks: never in the unique name's place, never with an
 * account's mark, never as a link, and nothing is read from them. Each
 * is set apart from the direction of the text around it (`bdi`), so
 * words written right to left re-order nothing of the wallet's own. The
 * plugin holds them to its rule of what is shown before they come here.
 *
 * Nothing is drawn where the issuer said neither.
 */
export const IssuerWords = ({
    displayName,
    description,
    className,
}: {
    displayName: string;
    description: string;
    className?: string;
}) =>
    displayName === "" && description === "" ? null : (
        <div className={cn("text-muted-foreground", className)} data-testid="issuer-words">
            {displayName !== "" && (
                <span className="font-medium" data-testid="issuer-display-name">
                    “<bdi>{displayName}</bdi>”
                </span>
            )}
            {displayName !== "" && description !== "" && " · "}
            {description !== "" && <bdi data-testid="issuer-description">{description}</bdi>}
        </div>
    );
