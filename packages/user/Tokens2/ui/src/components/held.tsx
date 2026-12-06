import type { Held, Wallet } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { useCommand } from "@/hooks/use-command";
import { commands } from "@/lib/commands";
import { formatAmount, isZero } from "@/lib/decimal";
import { FIRST_CUSTODIAN_KIND, custodyLink } from "@/lib/request-link";
import { isFuel, tokenName } from "@/lib/wallet";

import { Button } from "@shared/shadcn/ui/button";

// What somebody else holds for the user: a deposit at an exchange, fuel
// at the resource service. It is the user's, and it is not in the balance
// they spend from. Some of it they can take back themselves; some only
// its holder moves.

/** How to get it back, in one sentence. */
const way = (held: Held) =>
    held.frozen
        ? "The token's issuer has frozen it: nothing goes in or out until it is unfrozen."
        : held.withdrawable
          ? `It is yours, and ${held.custodian} keeps it until you take it back.`
          : isFuel(held)
            ? `It pays for this account's transactions. ${fuelSplit(held)}Only ${held.custodian} moves it.`
            : `It is yours, but only ${held.custodian} can move it.`;

/**
 * Where fuel is, once the billing service has said: the credit its
 * transactions are charged to, and what was bought since and waits to be
 * taken into it (gofractally/psibase#2408).
 */
const fuelSplit = (held: Held) =>
    held.credit === undefined || held.waiting === undefined
        ? ""
        : isZero(held.waiting)
          ? `All of it is your credit with ${held.custodian}. `
          : `${formatAmount(held.credit)} is your credit with ${held.custodian}; ${formatAmount(held.waiting)} waits in its escrow to be taken into it. `;

/**
 * What others hold for the user, of one token or of all. Shown only when
 * there is any.
 */
export const HeldForYou = ({
    wallet,
    tokenId,
}: {
    wallet: Wallet;
    tokenId?: number;
}) => {
    const withdraw = useCommand(commands.withdraw, {
        toast: {
            loading: "Withdrawing",
            success: "It is in your balance",
            error: "Could not withdraw",
        },
    });
    const rows = wallet.heldForMe.filter(
        (held) =>
            !isZero(held.amount) &&
            (tokenId === undefined || held.tokenId === tokenId),
    );
    if (rows.length === 0) return null;
    return (
        <section
            className="space-y-2.5 px-3.5 pb-3"
            data-testid="held-for-you"
        >
            {rows.map((held) => (
                <div
                    key={`${held.custodian}/${held.kind}/${held.tag}/${held.tokenId}`}
                    data-testid="held"
                    className="rounded-2xl border border-dashed px-3.5 py-2.5 text-[13px]"
                >
                    <div className="font-semibold">
                        <span className="tabular-nums">
                            {formatAmount(held.amount)}
                        </span>
                        {tokenId === undefined &&
                            ` ${tokenName(held.tokenId)}`}{" "}
                        {isFuel(held) ? "of fuel is" : "more is"} held
                        for you by {held.custodian}.
                    </div>
                    <div className="text-muted-foreground">{way(held)}</div>
                    {held.withdrawable && !held.frozen && (
                        <Button
                            size="sm"
                            variant="secondary"
                            className="mt-2 rounded-xl"
                            disabled={withdraw.isPending}
                            onClick={() =>
                                withdraw.mutate([
                                    held.tokenId,
                                    held.custodian,
                                    held.kind,
                                    held.tag,
                                    held.amount,
                                ])
                            }
                        >
                            Withdraw
                        </Button>
                    )}
                    {/* A custodian's own holding, the one without a tag:
                        the pages that add to it and take part of it. */}
                    {held.kind >= FIRST_CUSTODIAN_KIND && held.tag === "" && (
                        <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1">
                            <Link
                                className="underline underline-offset-2"
                                to={custodyLink("deposit", held)}
                                data-testid="held-deposit"
                            >
                                Deposit more
                            </Link>
                            {held.withdrawable && !held.wholeOnly && (
                                <Link
                                    className="underline underline-offset-2"
                                    to={custodyLink("withdraw", held)}
                                    data-testid="held-withdraw-part"
                                >
                                    Withdraw part
                                </Link>
                            )}
                        </div>
                    )}
                </div>
            ))}
        </section>
    );
};
