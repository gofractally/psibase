import { useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenFacts } from "@/components/token-facts";
import { TokenIcon } from "@/components/token-icon";
import { TokenSymbol } from "@/components/token-symbol";

import { useAddressState } from "@/hooks/use-address-state";
import { useCommand } from "@/hooks/use-command";
import { useOwnedTokens } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { commands, ownAddress } from "@/lib/commands";
import {
    MAX_ICON_BYTES,
    MAX_PRECISION,
    commaHint,
    exampleAmount,
    formatAmount,
    formatBytes,
    fromUnits,
    isZero,
    largestAmount,
    normalizeAmount,
    toUnits,
} from "@/lib/decimal";
import QueryKey from "@/lib/query-keys";
import { type TokenInfo } from "@/lib/schemas";
import { ACCOUNT_PATTERN, tokenName } from "@/lib/wallet";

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
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const ICON_TYPES = ["image/png", "image/jpeg", "image/webp"];

/**
 * Reads again what is not part of the live wallet: the list of tokens the
 * user owns and one token's public details.
 */
const useRefreshOwned = (user: string) => {
    const queryClient = useQueryClient();
    return (tokenId?: number) => {
        void queryClient.invalidateQueries({
            queryKey: QueryKey.ownedTokens(user),
        });
        if (tokenId !== undefined) {
            void queryClient.invalidateQueries({
                queryKey: QueryKey.token(tokenId),
            });
        }
    };
};

const CreateToken = ({ user }: { user: string }) => {
    const refresh = useRefreshOwned(user);
    const [precisionText, setPrecisionText] = useState("4");
    const [maxIssued, setMaxIssued] = useState("");

    const create = useCommand(commands.create, {
        toast: {
            loading: "Creating your token",
            success: "Token created",
            error: "Could not create the token",
        },
        onSuccess: () => {
            setMaxIssued("");
            // The new token is listed below, waiting to be accepted.
            refresh();
        },
    });

    const precision = /^\d{1,2}$/.test(precisionText)
        ? Number(precisionText)
        : NaN;
    const precisionOk = precision >= 0 && precision <= MAX_PRECISION;
    const normalized = precisionOk
        ? normalizeAmount(maxIssued, precision)
        : null;
    let maxError: string | null = null;
    if (precisionOk && maxIssued.trim() !== "") {
        if (normalized === null) {
            maxError =
                commaHint(maxIssued) ??
                `Enter a number no larger than ${formatAmount(
                    largestAmount(precision),
                )}, with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            maxError = "Enter more than zero.";
        }
    }
    const ready = precisionOk && normalized !== null && maxError === null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>Create a token</CardTitle>
                <CardDescription>
                    You will own it: only you can mint it and set its rules,
                    once you accept its ownership below. It gets the next free
                    number, and is known by that until you put a symbol you hold
                    on it.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    className="space-y-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (!ready || normalized === null || create.isPending)
                            return;
                        create.mutate([precision, normalized]);
                    }}
                >
                    <div className="space-y-1.5">
                        <Label htmlFor="create-precision">Decimal places</Label>
                        <Input
                            id="create-precision"
                            value={precisionText}
                            onChange={(e) => setPrecisionText(e.target.value)}
                            inputMode="numeric"
                            className="w-24"
                        />
                        <p
                            className={
                                precisionOk
                                    ? "text-muted-foreground text-sm"
                                    : "text-destructive text-sm"
                            }
                        >
                            {precisionOk
                                ? `Amounts will look like ${exampleAmount(precision)}. This cannot be changed later.`
                                : `Choose a whole number from 0 to ${MAX_PRECISION}.`}
                        </p>
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="create-max">
                            Most that can ever be minted
                        </Label>
                        <div className="flex gap-2">
                            <Input
                                id="create-max"
                                value={maxIssued}
                                onChange={(e) => setMaxIssued(e.target.value)}
                                inputMode="decimal"
                                autoComplete="off"
                                placeholder="1000000"
                            />
                            <Button
                                type="button"
                                variant="outline"
                                disabled={!precisionOk}
                                onClick={() =>
                                    setMaxIssued(largestAmount(precision))
                                }
                            >
                                Largest
                            </Button>
                        </div>
                        <p
                            className={
                                maxError
                                    ? "text-destructive text-sm"
                                    : "text-muted-foreground text-sm"
                            }
                        >
                            {maxError ?? "This cannot be changed later."}
                        </p>
                    </div>
                    <Button type="submit" disabled={!ready || create.isPending}>
                        Create token
                    </Button>
                </form>
            </CardContent>
        </Card>
    );
};

/**
 * A token whose ownership was sent to the user and waits to be accepted:
 * one the user just created, or one its owner is handing over.
 */
const PendingToken = ({ token, user }: { token: TokenInfo; user: string }) => {
    const refresh = useRefreshOwned(user);
    const accept = usePluginFunctionMutation(tokens2.issuer.acceptOwnership, {
        toast: {
            loading: "Accepting ownership",
            success: "You own the token",
            error: "Could not accept ownership",
        },
        onSuccess: () => refresh(token.id),
    });

    return (
        <Card
            className="border-primary/40"
            data-testid="pending-ownership"
            data-token={token.id}
        >
            <CardHeader className="flex flex-row items-center gap-3">
                <TokenIcon tokenId={token.id} iconHash={token.iconHash} />
                <div className="flex-1 space-y-1">
                    <CardTitle>
                        <Link
                            to={`/token/${token.id}`}
                            className="hover:underline"
                        >
                            {tokenName(token.id)}
                        </Link>
                    </CardTitle>
                    <CardDescription>
                        This token is yours to take. Accept its ownership to
                        mint it and set its rules.
                    </CardDescription>
                </div>
                <Button
                    size="sm"
                    disabled={accept.isPending}
                    onClick={() => accept.mutate([token.id])}
                >
                    Accept ownership
                </Button>
            </CardHeader>
        </Card>
    );
};

/** Something an owner can do once and never undo. */
type Permanent = "unrecallable" | "unfreezable";

const PERMANENT: Record<
    Permanent,
    { title: string; body: string; confirm: string }
> = {
    unrecallable: {
        title: "Give up taking this token back?",
        body: "After this you can never take this token from anyone who holds it, whatever happens. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
    unfreezable: {
        title: "Give up freezing?",
        body: "After this you can never freeze what anyone holds of this token. What is frozen now you can still unfreeze. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
};

/**
 * The issuer freezes or unfreezes an account's balance of its token:
 * frozen, nothing arrives there and nothing leaves, for everybody but the
 * issuer. The account's balance and whether it is frozen now are read
 * when an account is named (the node tells the token's issuer).
 */
const FreezeBalance = ({ token }: { token: TokenInfo }) => {
    const [account, setAccount] = useState("");
    const name = account.trim();
    const named = ACCOUNT_PATTERN.test(name);
    const at = useAddressState(token.id, ownAddress(name), named);
    const freeze = useCommand(commands.freeze, {
        toast: {
            loading: "Saving",
            success: "Saved",
            error: "Could not save",
        },
        onSuccess: () => void at.refetch(),
    });
    const frozen = at.data?.frozen ?? false;
    return (
        <div className="space-y-2" data-testid="freeze-balance">
            <Label htmlFor={`freeze-${token.id}`}>
                Freeze an account's balance
            </Label>
            <div className="flex flex-wrap items-center gap-2">
                <Input
                    id={`freeze-${token.id}`}
                    value={account}
                    onChange={(e) => setAccount(e.target.value)}
                    placeholder="account"
                    autoComplete="off"
                    className="max-w-xs"
                />
                <Button
                    variant="outline"
                    disabled={
                        !named ||
                        !at.isSuccess ||
                        freeze.isPending ||
                        (!frozen && token.unfreezable)
                    }
                    onClick={() =>
                        freeze.mutate([token.id, ownAddress(name), !frozen])
                    }
                >
                    {frozen ? "Unfreeze" : "Freeze"}
                </Button>
            </div>
            <p className="text-muted-foreground text-sm" data-testid="freeze-state">
                {!named
                    ? "Frozen, a balance takes nothing in and lets nothing out, for everybody but you."
                    : at.isPending
                      ? "Looking it up"
                      : at.isError
                        ? "That account's balance could not be read."
                        : `${name} holds ${formatAmount(at.data.amount)}. ${
                              frozen
                                  ? "Its balance is frozen."
                                  : token.unfreezable
                                    ? "Its balance is not frozen, and you gave up freezing."
                                    : "Its balance is not frozen."
                          }`}
            </p>
        </div>
    );
};

const IconUpload = ({
    token,
    onDone,
}: {
    token: TokenInfo;
    onDone: () => void;
}) => {
    const input = useRef<HTMLInputElement>(null);
    const [file, setFile] = useState<File | null>(null);

    const setIcon = usePluginFunctionMutation(tokens2.issuer.setIcon, {
        toast: {
            loading: "Uploading the icon",
            success: "Icon set",
            error: "Could not set the icon",
        },
        onSuccess: () => {
            setFile(null);
            if (input.current) input.current.value = "";
            onDone();
        },
    });
    const removeIcon = useCommand(commands.removeIcon, {
        toast: {
            loading: "Removing the icon",
            success: "Icon removed",
            error: "Could not remove the icon",
        },
        onSuccess: onDone,
    });

    const problem = !file
        ? null
        : !ICON_TYPES.includes(file.type)
          ? "Choose a PNG, JPEG or WebP image."
          : file.size > MAX_ICON_BYTES
            ? `That is too large: an icon is at most ${formatBytes(MAX_ICON_BYTES)}.`
            : file.size === 0
              ? "That file is empty."
              : null;
    const busy = setIcon.isPending || removeIcon.isPending;

    return (
        <div className="space-y-2">
            <Label htmlFor={`icon-${token.id}`}>Icon</Label>
            <div className="flex flex-wrap items-center gap-2">
                <Input
                    id={`icon-${token.id}`}
                    ref={input}
                    type="file"
                    accept={ICON_TYPES.join(",")}
                    className="max-w-xs"
                    onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                />
                <Button
                    variant="outline"
                    disabled={!file || problem !== null || busy}
                    onClick={async () => {
                        if (!file || problem !== null) return;
                        const image = new Uint8Array(await file.arrayBuffer());
                        setIcon.mutate([token.id, image, file.type]);
                    }}
                >
                    Upload
                </Button>
                {token.iconHash !== "" && (
                    <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={() => removeIcon.mutate([token.id])}
                    >
                        Remove icon
                    </Button>
                )}
            </div>
            <p
                className={
                    problem
                        ? "text-destructive text-sm"
                        : "text-muted-foreground text-sm"
                }
            >
                {problem
                    ? `${problem} (${formatBytes(file!.size)})`
                    : file
                      ? `${file.name}, ${formatBytes(file.size)}`
                      : `PNG, JPEG or WebP, at most ${formatBytes(MAX_ICON_BYTES)}. Anyone can see it.`}
            </p>
        </div>
    );
};

const OwnedToken = ({ token, user }: { token: TokenInfo; user: string }) => {
    const refreshOwned = useRefreshOwned(user);
    const refresh = () => refreshOwned(token.id);
    const [dialog, setDialog] = useState<
        "mint" | "take-back" | "destroy" | null
    >(null);
    const [confirming, setConfirming] = useState<Permanent | null>(null);

    const mint = useCommand(commands.mint, {
        toast: {
            loading: "Minting",
            success: "Minted into your balance",
            error: "Could not mint",
        },
        onSuccess: () => {
            setDialog(null);
            refresh();
        },
    });
    // What was "recall": the issuer's own transfer out of a holder's
    // balance, into its own balance (take back) or to the token's retired
    // address (destroy).
    const take = useCommand(commands.take, {
        toast: {
            loading: "Taking",
            success: "Taken",
            error: "Could not take",
        },
        onSuccess: () => {
            setDialog(null);
            refresh();
        },
    });
    const setFlag = useCommand(commands.setFlag, {
        toast: {
            loading: "Saving",
            success: "Saved",
            error: "Could not save",
        },
        onSuccess: () => {
            setConfirming(null);
            refresh();
        },
    });

    const issued = toUnits(token.issued, token.precision);
    const most = toUnits(token.maxIssued, token.precision);
    const mintable =
        issued !== null && most !== null && most >= issued
            ? fromUnits(most - issued, token.precision)
            : undefined;

    return (
        <Card data-testid="owned-token" data-token={token.id}>
            <CardHeader className="flex flex-row items-center gap-3">
                <TokenIcon tokenId={token.id} iconHash={token.iconHash} />
                <CardTitle className="flex-1">
                    <Link to={`/token/${token.id}`} className="hover:underline">
                        {tokenName(token.id)}
                    </Link>
                </CardTitle>
                <div className="flex gap-2">
                    <Button
                        size="sm"
                        disabled={mintable !== undefined && isZero(mintable)}
                        onClick={() => setDialog("mint")}
                    >
                        Mint
                    </Button>
                    {!token.unrecallable && (
                        <>
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setDialog("take-back")}
                            >
                                Take back
                            </Button>
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setDialog("destroy")}
                            >
                                Destroy
                            </Button>
                        </>
                    )}
                </div>
            </CardHeader>
            <CardContent className="space-y-6">
                <TokenFacts token={token} />

                <div className="flex flex-wrap gap-2">
                    <Button
                        variant="destructive"
                        size="sm"
                        disabled={token.unrecallable}
                        onClick={() => setConfirming("unrecallable")}
                    >
                        {token.unrecallable
                            ? "Can never be taken back"
                            : "Give up taking back, for good"}
                    </Button>
                    <Button
                        variant="destructive"
                        size="sm"
                        disabled={token.unfreezable}
                        onClick={() => setConfirming("unfreezable")}
                    >
                        {token.unfreezable
                            ? "Can never be frozen"
                            : "Give up freezing, for good"}
                    </Button>
                </div>

                <FreezeBalance token={token} />

                <TokenSymbol token={token} user={user} onDone={refresh} />

                <IconUpload token={token} onDone={refresh} />
            </CardContent>

            <AmountDialog
                open={dialog === "mint"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Mint ${tokenName(token.id)}`}
                description="New tokens go into your own balance. Send them on from there."
                precision={token.precision}
                max={mintable}
                askMemo
                confirmLabel="Mint"
                pending={mint.isPending}
                onSubmit={({ amount, memo }) =>
                    mint.mutate([token.id, amount, memo])
                }
            />
            <AmountDialog
                open={dialog === "take-back"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Take back ${tokenName(token.id)}`}
                description="This takes tokens out of a holder's balance into your own. The holder sees that you did it."
                precision={token.precision}
                accountLabel="From account"
                askMemo
                confirmLabel="Take back"
                destructive
                pending={take.isPending}
                onSubmit={({ amount, account, memo }) =>
                    take.mutate([
                        token.id,
                        ownAddress(account),
                        amount,
                        memo,
                        false,
                    ])
                }
            />
            <AmountDialog
                open={dialog === "destroy"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Destroy ${tokenName(token.id)}`}
                description="This takes tokens out of a holder's balance and destroys them. The holder sees that you did it."
                precision={token.precision}
                accountLabel="From account"
                askMemo
                confirmLabel="Take and destroy"
                destructive
                pending={take.isPending}
                onSubmit={({ amount, account, memo }) =>
                    take.mutate([
                        token.id,
                        ownAddress(account),
                        amount,
                        memo,
                        true,
                    ])
                }
            />
            <AlertDialog
                open={confirming !== null}
                onOpenChange={(open) => !open && setConfirming(null)}
            >
                {confirming && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                {PERMANENT[confirming].title}
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {tokenName(token.id)}:{" "}
                                {PERMANENT[confirming].body}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>Not now</AlertDialogCancel>
                            <AlertDialogAction
                                variant="destructive"
                                disabled={setFlag.isPending}
                                onClick={(e) => {
                                    e.preventDefault();
                                    setFlag.mutate([
                                        token.id,
                                        confirming,
                                        true,
                                    ]);
                                }}
                            >
                                {PERMANENT[confirming].confirm}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>
        </Card>
    );
};

export const Issuer = () => {
    const { user } = useWallet();
    const owned = useOwnedTokens(user);

    return (
        <PageContainer className="space-y-5 px-5 pt-1.5 lg:px-7 lg:pt-6">
            <div>
                <h1 className="text-3xl font-bold tracking-tight">Issue</h1>
                <div className="text-muted-foreground text-[13px]">
                    Create a token, and look after the ones you own
                </div>
            </div>
            <CreateToken user={user} />

            <div className="space-y-4">
                <h2 className="text-lg font-semibold">Tokens you own</h2>
                {owned.data?.more && (
                    // Only the first hundred are read: with more, no number.
                    <p
                        className="text-muted-foreground text-sm"
                        data-testid="owned-more"
                    >
                        100+ tokens. The first hundred are listed.
                    </p>
                )}
                {owned.isPending ? (
                    <Skeleton className="h-40 w-full" />
                ) : owned.isError ? (
                    <div className="text-sm">
                        <p>Your tokens could not be loaded.</p>
                        <Button
                            variant="outline"
                            className="mt-2"
                            onClick={() => owned.refetch()}
                        >
                            Try again
                        </Button>
                    </div>
                ) : owned.data.tokens.length === 0 ? (
                    <p className="text-muted-foreground text-sm">
                        You do not own any tokens. Create one above.
                    </p>
                ) : (
                    // Newest first: a token just created is at the top.
                    [...owned.data.tokens]
                        .reverse()
                        .map(({ token, ownershipPending }) =>
                            ownershipPending ? (
                                <PendingToken
                                    key={token.id}
                                    token={token}
                                    user={user}
                                />
                            ) : (
                                <OwnedToken
                                    key={token.id}
                                    token={token}
                                    user={user}
                                />
                            ),
                        )
                )}
            </div>
        </PageContainer>
    );
};
