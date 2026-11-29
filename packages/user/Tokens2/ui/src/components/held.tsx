import type { Held, Wallet } from "@/lib/schemas";

import { ChevronDown } from "lucide-react";
import { Link } from "react-router-dom";

import { formatAmount } from "@/lib/decimal";
import { tokenName, tokenOf } from "@/lib/wallet";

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

// Custody balances: tokens one account holds for another, recorded by
// the token service. Nothing here can be acted on from a wallet: the
// custodian (normally a service) holds and releases in its own code.

const Row = ({
    wallet,
    held,
    text,
}: {
    wallet: Wallet;
    held: Held;
    text: string;
}) => (
    <li className="flex items-center gap-3 py-3">
        <TokenIcon
            tokenId={held.tokenId}
            iconHash={tokenOf(wallet, held.tokenId)?.iconHash}
        />
        <div className="min-w-0 flex-1">
            <div className="font-medium tabular-nums">
                {formatAmount(held.amount)}{" "}
                <Link
                    to={`/token/${held.tokenId}`}
                    className="text-muted-foreground font-normal hover:underline"
                >
                    {tokenName(held.tokenId)}
                </Link>
            </div>
            <div className="text-muted-foreground truncate text-sm">{text}</div>
        </div>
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

/** What custodians hold for the user. Shown only when there is any. */
export const HeldForYou = ({ wallet }: { wallet: Wallet }) => {
    if (wallet.heldForMe.length === 0) return null;
    return (
        <Card data-testid="held-for-you">
            <CardHeader>
                <CardTitle>Held for you</CardTitle>
                <CardDescription>
                    Tokens that are yours and that someone else holds.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                {byCustodian(wallet.heldForMe).map(([custodian, rows]) => (
                    <div key={custodian}>
                        <ul className="divide-y">
                            {rows.map((held) => (
                                <Row
                                    key={held.tokenId}
                                    wallet={wallet}
                                    held={held}
                                    text={`by ${custodian}`}
                                />
                            ))}
                        </ul>
                        <p className="text-muted-foreground text-sm">
                            {custodian} holds these for you. To get them back,
                            ask {custodian}.
                        </p>
                    </div>
                ))}
            </CardContent>
        </Card>
    );
};

/** What the user, as a custodian, holds for others. Read-only. */
export const HoldingForOthers = ({ wallet }: { wallet: Wallet }) => {
    if (wallet.holding.length === 0) return null;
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
                            Tokens this account set aside as held for other
                            accounts. They are not part of your balance. A
                            service that holds tokens releases them in its own
                            code; there is nothing to do here.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <ul className="divide-y">
                            {wallet.holding.map((held) => (
                                <Row
                                    key={`${held.account}/${held.tokenId}`}
                                    wallet={wallet}
                                    held={held}
                                    text={`for ${held.account}`}
                                />
                            ))}
                        </ul>
                    </CardContent>
                </Card>
            </CollapsibleContent>
        </Collapsible>
    );
};
