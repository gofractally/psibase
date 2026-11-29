import { useState } from "react";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenSelect } from "@/components/token-select";

import { useWallet } from "@/hooks/use-wallet";
import { MAX_SUB_NAME_BYTES, byteLength, formatAmount } from "@/lib/decimal";
import { balanceOf, tokenName, tokenOf } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@shared/shadcn/ui/alert-dialog";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** A move between the balance and a sub-account that is being entered. */
type Move = {
    direction: "in" | "out";
    sub: string;
    tokenId: number;
    max: string;
};

export const SubAccounts = () => {
    const { wallet } = useWallet();
    const [name, setName] = useState("");
    const [move, setMove] = useState<Move | null>(null);
    // The token to move in, chosen per sub-account.
    const [moveIn, setMoveIn] = useState<{ sub: string; tokenId?: number }>({
        sub: "",
    });
    const [deleting, setDeleting] = useState<string | null>(null);

    // None of these refetch the wallet: their events update it.
    const createSub = usePluginFunctionMutation(tokens2.transfer.createSub, {
        toast: {
            loading: "Creating",
            success: "Created",
            error: "Could not create",
        },
        onSuccess: () => setName(""),
    });
    const deleteSub = usePluginFunctionMutation(tokens2.transfer.deleteSub, {
        toast: {
            loading: "Deleting",
            success: "Deleted",
            error: "Could not delete",
        },
        onSuccess: () => setDeleting(null),
    });
    const moved = {
        loading: "Moving",
        success: "Moved",
        error: "Could not move",
    };
    const toSub = usePluginFunctionMutation(tokens2.transfer.toSub, {
        toast: moved,
        onSuccess: () => setMove(null),
    });
    const fromSub = usePluginFunctionMutation(tokens2.transfer.fromSub, {
        toast: moved,
        onSuccess: () => setMove(null),
    });

    // Sub-accounts made by hand, and any other that holds something.
    const subs = [
        ...new Set([...wallet.subs, ...wallet.subBalances.map((s) => s.sub)]),
    ].sort();

    const trimmed = name.trim();
    const nameBytes = byteLength(trimmed);
    const nameError =
        nameBytes > MAX_SUB_NAME_BYTES
            ? `A name is at most ${MAX_SUB_NAME_BYTES} bytes.`
            : subs.includes(trimmed)
              ? "You already have a sub-account with that name."
              : null;

    return (
        <PageContainer className="max-w-2xl space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle>Sub-accounts</CardTitle>
                    <CardDescription>
                        A sub-account sets tokens aside under a name, such as
                        "savings". They stay yours, but cannot be sent until you
                        move them back to your balance.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <form
                        className="space-y-1.5"
                        onSubmit={(e) => {
                            e.preventDefault();
                            if (
                                trimmed === "" ||
                                nameError ||
                                createSub.isPending
                            )
                                return;
                            createSub.mutate([trimmed]);
                        }}
                    >
                        <Label htmlFor="sub-name">New sub-account</Label>
                        <div className="flex gap-2">
                            <Input
                                id="sub-name"
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder="Name"
                                autoComplete="off"
                            />
                            <Button
                                type="submit"
                                disabled={
                                    trimmed === "" ||
                                    nameError !== null ||
                                    createSub.isPending
                                }
                            >
                                Create
                            </Button>
                        </div>
                        {nameError && (
                            <p className="text-destructive text-sm">
                                {nameError}
                            </p>
                        )}
                    </form>
                </CardContent>
            </Card>

            {subs.length === 0 ? (
                <p className="text-muted-foreground text-center text-sm">
                    You have no sub-accounts. Create one above, then move tokens
                    into it.
                </p>
            ) : (
                subs.map((sub) => {
                    const balances = wallet.subBalances.filter(
                        (s) => s.sub === sub,
                    );
                    const chosen =
                        moveIn.sub === sub ? moveIn.tokenId : undefined;
                    const chosenBalance =
                        chosen === undefined
                            ? undefined
                            : balanceOf(wallet, chosen);
                    return (
                        <Card key={sub}>
                            <CardHeader className="flex flex-row items-center justify-between gap-3">
                                <CardTitle className="truncate">
                                    {sub}
                                </CardTitle>
                                {/* Only an empty one made by hand can be
                                    deleted; any other goes when it empties. */}
                                {wallet.subs.includes(sub) && (
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        disabled={balances.length > 0}
                                        title={
                                            balances.length > 0
                                                ? "Move its tokens back first"
                                                : undefined
                                        }
                                        onClick={() => setDeleting(sub)}
                                    >
                                        Delete
                                    </Button>
                                )}
                            </CardHeader>
                            <CardContent className="space-y-4">
                                {balances.length === 0 ? (
                                    <p className="text-muted-foreground text-sm">
                                        Empty.
                                    </p>
                                ) : (
                                    <ul className="divide-y">
                                        {balances.map((b) => (
                                            <li
                                                key={b.tokenId}
                                                className="flex items-center justify-between gap-3 py-2"
                                            >
                                                <span>
                                                    <span className="tabular-nums">
                                                        {formatAmount(b.amount)}
                                                    </span>{" "}
                                                    <span className="text-muted-foreground">
                                                        {tokenName(b.tokenId)}
                                                    </span>
                                                </span>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setMove({
                                                            direction: "out",
                                                            sub,
                                                            tokenId: b.tokenId,
                                                            max: b.amount,
                                                        })
                                                    }
                                                >
                                                    Move back
                                                </Button>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                                {wallet.balances.length > 0 && (
                                    <div className="flex gap-2">
                                        <div className="min-w-0 flex-1">
                                            <TokenSelect
                                                wallet={wallet}
                                                value={chosen}
                                                onChange={(tokenId) =>
                                                    setMoveIn({ sub, tokenId })
                                                }
                                                placeholder="Token to move in"
                                            />
                                        </div>
                                        <Button
                                            disabled={
                                                chosen === undefined ||
                                                chosenBalance === undefined
                                            }
                                            onClick={() =>
                                                chosen !== undefined &&
                                                chosenBalance !== undefined &&
                                                setMove({
                                                    direction: "in",
                                                    sub,
                                                    tokenId: chosen,
                                                    max: chosenBalance,
                                                })
                                            }
                                        >
                                            Move in
                                        </Button>
                                    </div>
                                )}
                            </CardContent>
                        </Card>
                    );
                })
            )}

            {move && (
                <AmountDialog
                    open
                    onOpenChange={(open) => !open && setMove(null)}
                    title={
                        move.direction === "in"
                            ? `Move ${tokenName(move.tokenId)} into ${move.sub}`
                            : `Move ${tokenName(move.tokenId)} back to your balance`
                    }
                    precision={tokenOf(wallet, move.tokenId)?.precision ?? 0}
                    max={move.max}
                    confirmLabel="Move"
                    pending={toSub.isPending || fromSub.isPending}
                    onSubmit={({ amount }) =>
                        (move.direction === "in" ? toSub : fromSub).mutate([
                            move.tokenId,
                            move.sub,
                            amount,
                        ])
                    }
                />
            )}

            <AlertDialog
                open={deleting !== null}
                onOpenChange={(open) => !open && setDeleting(null)}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            Delete the sub-account "{deleting}"?
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            It is empty, so nothing is lost. You can create it
                            again later.
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>Keep it</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={deleteSub.isPending}
                            onClick={(e) => {
                                e.preventDefault();
                                if (deleting !== null)
                                    deleteSub.mutate([deleting]);
                            }}
                        >
                            Delete
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </PageContainer>
    );
};
