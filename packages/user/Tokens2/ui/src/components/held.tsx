import type { Held, Wallet } from "@/lib/schemas";

import { ChevronDown } from "lucide-react";
import { Link } from "react-router-dom";

import { formatAmount, isZero } from "@/lib/decimal";
import { tokenName, tokenOf } from "@/lib/wallet";

import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import {
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
} from "@shared/shadcn/ui/collapsible";

import { TokenIcon } from "./token-icon";

// Escrows: tokens one account (the trustee, normally a service) holds
// for another. Some the user may take back themselves (a deposit at an
// exchange); some only the trustee moves (fuel).

/** The type of escrow the resource service holds fuel in. */
const FUEL = 2;

/** What an escrow is called: fuel is fuel, the rest is "held". */
export const heldLabel = (held: Held) =>
    held.kind === FUEL ? `Fuel, held by ${held.custodian}` : `Held by ${held.custodian}`;

const Row = ({
    wallet,
    tokenId,
    amount,
    text,
    children,
}: {
    wallet: Wallet;
    tokenId: number;
    amount: string;
    text: string;
    children?: React.ReactNode;
}) => (
    <li className="flex flex-wrap items-center gap-3 py-3">
        <TokenIcon
            tokenId={tokenId}
            iconHash={tokenOf(wallet, tokenId)?.iconHash}
        />
        <div className="min-w-0 flex-1">
            <div className="font-medium tabular-nums">
                {formatAmount(amount)}{" "}
                <Link
                    to={`/token/${tokenId}`}
                    className="text-muted-foreground font-normal hover:underline"
                >
                    {tokenName(tokenId)}
                </Link>
            </div>
            <div className="text-muted-foreground text-sm">{text}</div>
        </div>
        {children}
    </li>
);

/** The rows of each custodian together, in the order they came. */
export function byCustodian(rows: Held[]): [string, Held[]][] {
    const groups = new Map<string, Held[]>();
    for (const row of rows) {
        const group = groups.get(row.custodian);
        if (group) group.push(row);
        else groups.set(row.custodian, [row]);
    }
    return [...groups];
}

/** What others hold for the user. Shown only when there is any. */
export const HeldForYou = ({ wallet }: { wallet: Wallet }) => {
    const withdraw = usePluginFunctionMutation(tokens2.transfer.withdraw, {
        toast: {
            loading: "Withdrawing",
            success: "It is in your balance",
            error: "Could not withdraw",
        },
    });
    const rows = wallet.heldForMe.filter((held) => !isZero(held.amount));
    if (rows.length === 0) return null;
    return (
        <Card data-testid="held-for-you">
            <CardHeader>
                <CardTitle>Held for you</CardTitle>
                <CardDescription>
                    Tokens someone else holds for you. Some you can take back
                    yourself; some, like fuel, only their holder moves.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul className="divide-y">
                    {rows.map((held) => (
                        <Row
                            key={`${held.custodian}/${held.kind}/${held.tag}/${held.tokenId}`}
                            wallet={wallet}
                            tokenId={held.tokenId}
                            amount={held.amount}
                            text={
                                held.withdrawable
                                    ? heldLabel(held)
                                    : `${heldLabel(held)}. Only ${held.custodian} can move it.`
                            }
                        >
                            {held.withdrawable && (
                                <Button
                                    size="sm"
                                    variant="outline"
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
                        </Row>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
};

/**
 * What the user holds for others, as totals: transfers they sent that
 * still wait are listed where they can be cancelled; anything else this
 * account is trustee of is moved by its own code. Read-only.
 */
export const HoldingForOthers = ({ wallet }: { wallet: Wallet }) => {
    const rows = wallet.balances.filter((b) => !isZero(b.heldForOthers));
    if (rows.length === 0) return null;
    return (
        <Collapsible data-testid="holding-for-others">
            <CollapsibleTrigger className="text-muted-foreground flex items-center gap-1 text-sm">
                Advanced: you hold for others
                <ChevronDown className="size-4" />
            </CollapsibleTrigger>
            <CollapsibleContent className="pt-3">
                <Card>
                    <CardHeader>
                        <CardTitle>You hold for others</CardTitle>
                        <CardDescription>
                            The total of each token this account holds for
                            other accounts: transfers you sent that are not yet
                            accepted, and anything it holds as a trustee. It
                            is not part of your balance.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <ul className="divide-y">
                            {rows.map((b) => (
                                <Row
                                    key={b.tokenId}
                                    wallet={wallet}
                                    tokenId={b.tokenId}
                                    amount={b.heldForOthers}
                                    text="held for others"
                                />
                            ))}
                        </ul>
                    </CardContent>
                </Card>
            </CollapsibleContent>
        </Collapsible>
    );
};
