import dayjs from "dayjs";
import { useState } from "react";
import { Link } from "react-router-dom";

import { WaitingForYou } from "@/components/pending-transfers";
import { TokenIcon } from "@/components/token-icon";
import { TokenSelect } from "@/components/token-select";

import { useHistory } from "@/hooks/use-history";
import { useWallet } from "@/hooks/use-wallet";
import { describeActivity } from "@/lib/activity";
import { formatAmount } from "@/lib/decimal";
import { tokenName, tokenOf } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const EFFECT = {
    in: { sign: "+", className: "text-emerald-500" },
    out: { sign: "−", className: "text-red-500" },
    none: { sign: "", className: "text-muted-foreground" },
} as const;

export const History = () => {
    const { user, wallet } = useWallet();
    const [tokenId, setTokenId] = useState<number | undefined>(undefined);
    const history = useHistory(user, tokenId ?? 0);
    const items = history.data?.pages.flatMap((page) => page.items) ?? [];

    return (
        <PageContainer className="space-y-6">
            <WaitingForYou wallet={wallet} user={user} />

            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                    <CardTitle>History</CardTitle>
                    <div className="w-64 max-w-full">
                        <TokenSelect
                            wallet={wallet}
                            value={tokenId}
                            onChange={setTokenId}
                            noneLabel="All tokens"
                        />
                    </div>
                </CardHeader>
                <CardContent>
                    {history.isPending ? (
                        <div className="space-y-3">
                            <Skeleton className="h-12 w-full" />
                            <Skeleton className="h-12 w-full" />
                            <Skeleton className="h-12 w-full" />
                        </div>
                    ) : history.isError ? (
                        <div className="py-6 text-center">
                            <p className="text-sm">
                                Your history could not be loaded.
                            </p>
                            <Button
                                variant="outline"
                                className="mt-3"
                                onClick={() => history.refetch()}
                            >
                                Try again
                            </Button>
                        </div>
                    ) : items.length === 0 ? (
                        <p className="text-muted-foreground py-8 text-center text-sm">
                            Nothing has happened here yet. What you send and
                            receive will be listed as it happens.
                        </p>
                    ) : (
                        <ul className="divide-y">
                            {items.map((item) => {
                                const text = describeActivity(item, user);
                                const effect = EFFECT[text.effect];
                                return (
                                    <li
                                        key={item.cursor}
                                        className="flex items-center gap-3 py-3"
                                    >
                                        <TokenIcon
                                            tokenId={item.tokenId}
                                            iconHash={
                                                tokenOf(wallet, item.tokenId)
                                                    ?.iconHash
                                            }
                                        />
                                        <div className="min-w-0 flex-1">
                                            <div className="truncate font-medium">
                                                {text.title}
                                            </div>
                                            {item.memo && (
                                                <div className="text-muted-foreground truncate text-sm">
                                                    {item.memo}
                                                </div>
                                            )}
                                            <div className="text-muted-foreground text-xs">
                                                {item.time &&
                                                dayjs(item.time).isValid()
                                                    ? dayjs(item.time).format(
                                                          "lll",
                                                      )
                                                    : "Time not known"}
                                            </div>
                                        </div>
                                        <div className="text-right">
                                            <div
                                                className={cn(
                                                    "font-medium tabular-nums",
                                                    effect.className,
                                                )}
                                            >
                                                {effect.sign}
                                                {formatAmount(item.amount)}
                                            </div>
                                            <Link
                                                to={`/token/${item.tokenId}`}
                                                className="text-muted-foreground text-xs hover:underline"
                                            >
                                                {tokenName(item.tokenId)}
                                            </Link>
                                        </div>
                                    </li>
                                );
                            })}
                        </ul>
                    )}
                    {history.hasNextPage && (
                        <div className="pt-4 text-center">
                            <Button
                                variant="outline"
                                disabled={history.isFetchingNextPage}
                                onClick={() => history.fetchNextPage()}
                            >
                                {history.isFetchingNextPage
                                    ? "Loading"
                                    : "Load more"}
                            </Button>
                        </div>
                    )}
                </CardContent>
            </Card>
        </PageContainer>
    );
};
