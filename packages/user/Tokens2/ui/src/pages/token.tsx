import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenFacts } from "@/components/token-facts";
import { TokenIcon } from "@/components/token-icon";

import { useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount, isZero } from "@/lib/decimal";
import { balanceOf, tokenName, tokenOf, zeroOf } from "@/lib/wallet";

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

export const TokenPage = () => {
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

    const setTokenAutoAccept = usePluginFunctionMutation(
        tokens2.settings.setTokenAutoAccept,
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
        return (
            <PageContainer className="max-w-xl">
                <Card>
                    <CardHeader>
                        <CardTitle>
                            {lookup.isError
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
    // Said for this token alone: there is no setting for all tokens.
    const autoAccept =
        wallet.tokenSettings.find((s) => s.tokenId === tokenId)?.autoAccept ??
        false;
    // Agreeing to the token's terms happens once, the first time it is
    // accepted (or when the user made it). Accepting automatically is a
    // separate choice, open only after that.
    const agreed = wallet.agreed.includes(tokenId);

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
                                Held for you, on top of your balance. To get
                                these back, ask whoever holds them.
                            </div>
                            <ul className="divide-y">
                                {heldForMe.map((h) => (
                                    <li
                                        key={h.custodian}
                                        className="flex justify-between gap-4 py-1.5 text-sm"
                                    >
                                        <span className="truncate">
                                            by {h.custodian}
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
                                {!agreed
                                    ? `You have not accepted ${tokenName(tokenId)} yet. The first time you accept it you agree to its terms; after that you can have it arrive automatically.`
                                    : autoAccept
                                      ? `What people send you of ${tokenName(tokenId)} goes straight into your balance.`
                                      : `What people send you of ${tokenName(tokenId)} waits until you accept or decline it. You have agreed to its terms already: accepting a payment says nothing more about them.`}{" "}
                                This is chosen for each token by itself.
                            </p>
                        </div>
                        <Switch
                            id="token-auto-accept"
                            checked={autoAccept}
                            // Turning it on needs the agreement; turning
                            // it off never does.
                            disabled={
                                (!agreed && !autoAccept) ||
                                setTokenAutoAccept.isPending
                            }
                            onCheckedChange={(on) =>
                                setTokenAutoAccept.mutate([tokenId, on])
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
