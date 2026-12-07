import type { TokenInfo } from "@/lib/schemas";

import { useQueryClient } from "@tanstack/react-query";

import { useAcceptance } from "@/hooks/use-acceptance";
import { useCommand } from "@/hooks/use-command";
import { commands } from "@/lib/commands";
import { issuerRights, termsUrl } from "@/lib/issuer";
import QueryKey from "@/lib/query-keys";
import { tokenName } from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";

/**
 * What a token's issuer may do, each right as a sentence, with the
 * issuer's name and the link to its own site. Shown before a token is
 * accepted, and with a token's details.
 */
export const IssuerTerms = ({
    token,
    rights = true,
}: {
    token: TokenInfo;
    /** Off where the rights are listed beside it already. */
    rights?: boolean;
}) => (
    <div className="space-y-2" data-testid="issuer-terms">
        <div className="text-sm">
            Issued by{" "}
            <b data-testid="token-issuer">{token.issuer}</b>, the account
            that created it. A token's issuer never changes.
        </div>
        {rights && (
            <ul className="list-disc space-y-1 pl-5 text-sm">
                {issuerRights(token).map((right) => (
                    <li
                        key={right.key}
                        data-testid={`issuer-right-${right.key}`}
                        data-held={right.held}
                    >
                        {right.text}
                    </li>
                ))}
            </ul>
        )}
        <div className="text-sm">
            The token's terms are on its issuer's own site, where you can
            also accept or refuse it:{" "}
            {/* A link the user opens: the address every issuer serves
                its token's terms at. The wallet does not load that page
                or show any of it here: it is the issuer's, not the
                wallet's. */}
            <a
                href={termsUrl(token.issuer, token)}
                target="_blank"
                rel="noopener noreferrer"
                className="break-all underline underline-offset-2"
                data-testid="issuer-terms-link"
            >
                {termsUrl(token.issuer, token)}
            </a>
        </div>
    </div>
);

/**
 * ACCEPTING A TOKEN, the step before anything of it can be claimed: the
 * user has no balance of this token, so what is sent to them waits, held
 * under its sender. Accepting is agreeing to the issuer's terms, so the
 * panel names the issuer, says what the issuer may do, and links to the
 * issuer's site; then it offers the acceptance. Where the issuer has
 * rejected the account it says so and offers nothing.
 *
 * `waiting`: something waits for the user, which the buttons beside each
 * payment claim together with the acceptance.
 */
export const AcceptToken = ({
    user,
    token,
    waiting,
}: {
    user: string;
    token: TokenInfo;
    waiting: boolean;
}) => {
    const client = useQueryClient();
    const name = tokenName(token.id);
    const standing = useAcceptance(user, token.id);
    // The token as just read, where it was: its settings are what the
    // user agrees to.
    const shown = standing.data?.token ?? token;
    const accept = useCommand(commands.acceptToken, {
        toast: {
            loading: `Accepting ${name}`,
            success: `You accepted ${name}`,
            error: `Could not accept ${name}`,
        },
        onSuccess: () =>
            void client.invalidateQueries({
                queryKey: QueryKey.acceptance(user, token.id),
            }),
    });
    // Accepted meanwhile (the live wallet follows by itself): nothing to offer.
    if (standing.data?.accepted) return null;
    const refused = standing.data?.refused ?? false;

    return (
        <section
            className="border-primary/40 mx-3.5 mb-3 space-y-3 rounded-2xl border px-4 py-4"
            data-testid="accept-token"
            data-token={token.id}
            data-refused={refused}
        >
            <div>
                <div className="text-sm font-semibold">
                    {refused
                        ? `You cannot accept ${name}`
                        : `Accept ${name} before you hold it`}
                </div>
                <p className="text-muted-foreground mt-0.5 text-sm">
                    You have not accepted this token. Until you do, what
                    you are sent of it waits, held by its sender, and you
                    can claim none of it. Accepting a token is agreeing to
                    its issuer's terms, once, for this token alone.
                </p>
            </div>

            <IssuerTerms token={shown} />

            {refused ? (
                <p className="text-sm font-medium" data-testid="accept-refused">
                    {shown.issuer}, the issuer, has rejected this account
                    for {name}. You cannot accept it.{" "}
                    {waiting &&
                        "What waits for you can be sent back to its sender."}
                </p>
            ) : (
                <>
                    {shown.approvesHolders && (
                        <p className="text-sm" data-testid="accept-approval">
                            {standing.data?.standing === "approved"
                                ? `${shown.issuer} has approved this account.`
                                : `${shown.issuer} has not approved this account in advance. Accepting asks the issuer: if it does not approve, nothing is accepted and you are told why.`}
                        </p>
                    )}
                    <div className="flex flex-wrap items-center gap-2">
                        <Button
                            size="sm"
                            className="rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                            disabled={accept.isPending || standing.isPending}
                            onClick={() => accept.mutate([token.id])}
                        >
                            Accept this token
                        </Button>
                        {waiting && (
                            <span className="text-muted-foreground text-xs">
                                Or accept it together with a payment, below.
                            </span>
                        )}
                    </div>
                    {standing.isError && (
                        <p className="text-muted-foreground text-xs">
                            Whether the issuer has approved or rejected
                            this account could not be read. If it has
                            rejected it, accepting fails and says so.
                        </p>
                    )}
                </>
            )}
        </section>
    );
};
