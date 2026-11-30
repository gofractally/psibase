import { ArrowDownLeft, ArrowUpRight } from "lucide-react";
import { Link, useNavigate } from "react-router-dom";

import { HeldForYou, HoldingForOthers } from "@/components/held";
import {
    AwaitingAcceptance,
    WaitingForYou,
} from "@/components/pending-transfers";
import { TokenIcon } from "@/components/token-icon";

import { useWallet } from "@/hooks/use-wallet";
import { formatAmount } from "@/lib/decimal";
import { listedBalances, tokenName, tokenOf } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

export const Balances = () => {
    const { user, wallet } = useWallet();
    const navigate = useNavigate();
    const balances = listedBalances(wallet);

    return (
        <PageContainer className="space-y-6">
            <WaitingForYou wallet={wallet} user={user} />
            <AwaitingAcceptance wallet={wallet} user={user} />

            <Card>
                <CardHeader>
                    <CardTitle>Your tokens</CardTitle>
                    {balances.length > 0 && (
                        <CardDescription>
                            Choose a token to see its details.
                        </CardDescription>
                    )}
                </CardHeader>
                <CardContent>
                    {balances.length === 0 ? (
                        <div className="py-8 text-center">
                            <p className="font-medium">
                                You have no tokens yet
                            </p>
                            <p className="text-muted-foreground mx-auto mt-1 max-w-sm text-sm">
                                To receive some, give the sender your account
                                name, <span className="font-mono">{user}</span>,
                                or send them a payment request.
                            </p>
                            <Button asChild className="mt-4">
                                <Link to="/receive">Receive</Link>
                            </Button>
                        </div>
                    ) : (
                        <ul className="divide-y">
                            {balances.map((b) => (
                                <li
                                    key={b.tokenId}
                                    className="flex flex-wrap items-center gap-3 py-3"
                                >
                                    <Link
                                        to={`/token/${b.tokenId}`}
                                        className="flex min-w-0 flex-1 items-center gap-3"
                                    >
                                        <TokenIcon
                                            tokenId={b.tokenId}
                                            iconHash={
                                                tokenOf(wallet, b.tokenId)
                                                    ?.iconHash
                                            }
                                        />
                                        <span className="min-w-0">
                                            <span className="block font-medium hover:underline">
                                                {tokenName(b.tokenId)}
                                            </span>
                                            <span className="block truncate text-lg tabular-nums">
                                                {formatAmount(b.amount)}
                                            </span>
                                        </span>
                                    </Link>
                                    <div className="flex gap-2">
                                        <Button
                                            size="sm"
                                            onClick={() =>
                                                navigate("/send", {
                                                    state: { token: b.tokenId },
                                                })
                                            }
                                        >
                                            <ArrowUpRight />
                                            Send
                                        </Button>
                                        <Button
                                            size="sm"
                                            variant="outline"
                                            onClick={() =>
                                                navigate("/receive", {
                                                    state: { token: b.tokenId },
                                                })
                                            }
                                        >
                                            <ArrowDownLeft />
                                            Receive
                                        </Button>
                                    </div>
                                </li>
                            ))}
                        </ul>
                    )}
                </CardContent>
            </Card>

            <HeldForYou wallet={wallet} />
            <HoldingForOthers wallet={wallet} />
        </PageContainer>
    );
};
