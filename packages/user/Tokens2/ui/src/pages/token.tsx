import { useState } from "react";
import { Link, Navigate, useNavigate, useParams } from "react-router-dom";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenFacts } from "@/components/token-facts";
import { TokenIcon } from "@/components/token-icon";

import { useFoundToken, useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount, isZero } from "@/lib/decimal";
import { heldLabel } from "@/components/held";
import { balanceOf, stateOf, tokenName, tokenOf, zeroOf } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { Switch } from "@shared/shadcn/ui/switch";

const saving = {
    loading: "Saving",
    success: "Saved",
    error: "Could not save",
};

const NoSuchToken = ({ failed }: { failed: boolean }) => (
    <PageContainer className="max-w-xl">
        <Card>
            <CardHeader>
                <CardTitle>
                    {failed
                        ? "This token could not be loaded"
                        : "There is no such token"}
                </CardTitle>
            </CardHeader>
            <CardContent>
                <Button asChild variant="outline">
                    <Link to="/">Back to your tokens</Link>
                </Button>
            </CardContent>
        </Card>
    </PageContainer>
);

/**
 * /token/<number>, or /token/<symbol>, which goes on to the number: a
 * token's number never changes, and its symbol can.
 */
export const TokenPage = () => {
    const { id = "" } = useParams();
    const bySymbol = /^[A-Za-z]{3,7}$/.test(id);
    const found = useFoundToken(bySymbol ? id : "");
    if (!bySymbol) return <TokenDetails />;
    if (found.data) {
        return <Navigate to={`/token/${found.data.id}`} replace />;
    }
    if (found.isPending) {
        return (
            <PageContainer className="max-w-xl">
                <Skeleton className="h-64 w-full" />
            </PageContainer>
        );
    }
    return <NoSuchToken failed={found.isError} />;
};

const TokenDetails = () => {
    const { id } = useParams();
    const tokenId = id && /^[1-9]\d{0,9}$/.test(id) ? Number(id) : undefined;
    const { wallet } = useWallet();
    const navigate = useNavigate();
    const [burnOpen, setBurnOpen] = useState(false);

    // A token the wallet mentions is kept current with the wallet. Any
    // other is read once: its details are public.
    const held = tokenId === undefined ? undefined : tokenOf(wallet, tokenId);
    const lookup = useToken(tokenId, held === undefined);
    const token = held ?? lookup.data ?? undefined;

    const setTokenState = usePluginFunctionMutation(
        tokens2.settings.setTokenState,
        { toast: saving },
    );
    const burn = usePluginFunctionMutation(tokens2.transfer.burn, {
        toast: {
            loading: "Burning",
            success: "Burned",
            error: "Could not burn",
        },
        onSuccess: () => setBurnOpen(false),
    });

    if (tokenId === undefined || (!token && !lookup.isPending)) {
        return <NoSuchToken failed={lookup.isError} />;
    }
    if (!token) {
        return (
            <PageContainer className="max-w-xl">
                <Skeleton className="h-64 w-full" />
            </PageContainer>
        );
    }

    const balance = balanceOf(wallet, tokenId);
    const hasBalance = balance !== undefined && !isZero(balance);
    const heldForMe = wallet.heldForMe.filter((h) => h.tokenId === tokenId);
    // What happens to this token when it is sent to the user: it waits to
    // be accepted (the default), it lands, or it is refused. Said for
    // this token alone: there is no setting for all tokens.
    const state = stateOf(wallet, tokenId);
    const name = tokenName(tokenId);

    return (
        <PageContainer className="max-w-xl space-y-6">
            <Card>
                <CardHeader className="flex flex-row items-center gap-4">
                    <TokenIcon
                        tokenId={tokenId}
                        iconHash={token.iconHash}
                        className="size-12 text-sm"
                    />
                    <div className="min-w-0 flex-1">
                        <CardTitle>{tokenName(tokenId)}</CardTitle>
                        <CardDescription>
                            {tokenId === wallet.sysToken
                                ? "The token this network charges in"
                                : "You have"}
                        </CardDescription>
                        <div className="truncate text-2xl font-semibold tabular-nums">
                            {formatAmount(balance ?? zeroOf(token))}
                        </div>
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-wrap gap-2">
                        <Button
                            disabled={!hasBalance}
                            onClick={() =>
                                navigate("/send", { state: { token: tokenId } })
                            }
                        >
                            Send
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                navigate("/receive", {
                                    state: { token: tokenId },
                                })
                            }
                        >
                            Receive
                        </Button>
                        <Button
                            variant="ghost"
                            className="ml-auto"
                            disabled={!hasBalance}
                            onClick={() => setBurnOpen(true)}
                        >
                            Burn
                        </Button>
                    </div>
                    {heldForMe.length > 0 && (
                        <div data-testid="held-for-you">
                            <div className="text-muted-foreground text-sm">
                                Held for you, on top of your balance.
                            </div>
                            <ul className="divide-y">
                                {heldForMe.map((h) => (
                                    <li
                                        key={`${h.custodian}/${h.kind}/${h.tag}`}
                                        className="flex justify-between gap-4 py-1.5 text-sm"
                                    >
                                        <span className="truncate">
                                            {heldLabel(h)}
                                        </span>
                                        <span className="tabular-nums">
                                            {formatAmount(h.amount)}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </div>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>Receiving this token</CardTitle>
                </CardHeader>
                <CardContent className="space-y-3">
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor="token-auto-accept">
                                Accept this token automatically
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                {state === "accept"
                                    ? `What people send you of ${name} goes straight into your balance.`
                                    : state === "reject"
                                      ? `Nobody can send you ${name}.`
                                      : `What people send you of ${name} waits until you accept or decline it.`}{" "}
                                Accepting a token is agreeing to its terms, so
                                this is chosen for each token by itself.
                            </p>
                        </div>
                        <Switch
                            id="token-auto-accept"
                            checked={state === "accept"}
                            disabled={setTokenState.isPending}
                            onCheckedChange={(on) =>
                                setTokenState.mutate([
                                    tokenId,
                                    on ? "accept" : "ask",
                                ])
                            }
                        />
                    </div>
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor="token-reject">
                                Refuse this token
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                A transfer of {name} to you fails, so that it
                                never waits for you either. What you hold of
                                it, and what already waits, is not touched.
                            </p>
                        </div>
                        <Switch
                            id="token-reject"
                            checked={state === "reject"}
                            disabled={setTokenState.isPending}
                            onCheckedChange={(on) =>
                                setTokenState.mutate([
                                    tokenId,
                                    on ? "reject" : "ask",
                                ])
                            }
                        />
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>About this token</CardTitle>
                    <CardDescription>
                        Anyone can see these details.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <TokenFacts token={token} />
                </CardContent>
            </Card>

            <AmountDialog
                open={burnOpen}
                onOpenChange={setBurnOpen}
                title={`Burn ${tokenName(tokenId)}`}
                description="Burning destroys tokens from your balance. Nobody gets them and it cannot be undone."
                precision={token.precision}
                max={balance}
                askMemo
                confirmLabel="Burn for good"
                destructive
                pending={burn.isPending}
                onSubmit={({ amount, memo }) =>
                    burn.mutate([tokenId, amount, memo])
                }
            />
        </PageContainer>
    );
};
