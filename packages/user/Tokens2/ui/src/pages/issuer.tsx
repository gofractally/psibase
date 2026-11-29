import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import { AmountDialog } from "@/components/amount-dialog";
import { TokenFacts } from "@/components/token-facts";
import { TokenIcon } from "@/components/token-icon";

import { useOwnedTokens } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import {
    MAX_ICON_BYTES,
    MAX_PRECISION,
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
import {
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
} from "@shared/shadcn/ui/collapsible";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { Switch } from "@shared/shadcn/ui/switch";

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
    const [created, setCreated] = useState(false);

    const create = usePluginFunctionMutation(tokens2.issuer.create, {
        toast: {
            loading: "Creating your token",
            success: "Token created",
            error: "Could not create the token",
        },
        onSuccess: () => {
            setMaxIssued("");
            setCreated(true);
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
            maxError = `Enter a number no larger than ${formatAmount(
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
                    You will own it: only you can mint it and set its rules. It
                    gets the next free number; there are no names or symbols.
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
                    {created && (
                        <p className="text-sm">
                            Your token was created. If it is not listed under
                            "Tokens you own", it is waiting for you: accept its
                            ownership at the bottom of this page.
                        </p>
                    )}
                </form>
            </CardContent>
        </Card>
    );
};

const AcceptOwnership = ({ user }: { user: string }) => {
    const refresh = useRefreshOwned(user);
    const [text, setText] = useState("");
    const tokenId = /^[1-9]\d{0,9}$/.test(text) ? Number(text) : undefined;

    const accept = usePluginFunctionMutation(tokens2.issuer.acceptOwnership, {
        toast: {
            loading: "Accepting ownership",
            success: "You own the token",
            error: "Could not accept ownership",
        },
        onSuccess: (_data, [id]) => {
            setText("");
            refresh(id);
        },
    });

    return (
        <Card>
            <CardHeader>
                <CardTitle>Accept ownership</CardTitle>
                <CardDescription>
                    A token that was created for you, or that its owner handed
                    to you, is yours once you accept it. Enter its number.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    className="flex gap-2"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (tokenId === undefined || accept.isPending) return;
                        accept.mutate([tokenId]);
                    }}
                >
                    <Input
                        aria-label="Token number"
                        value={text}
                        onChange={(e) => setText(e.target.value)}
                        inputMode="numeric"
                        placeholder="Token number"
                        autoComplete="off"
                        className="w-48"
                    />
                    <Button
                        type="submit"
                        variant="outline"
                        disabled={tokenId === undefined || accept.isPending}
                    >
                        Accept ownership
                    </Button>
                </form>
            </CardContent>
        </Card>
    );
};

/** Something an owner can do once and never undo. */
type Permanent = "unrecallable" | "policy-locked";

const PERMANENT: Record<
    Permanent,
    { title: string; body: string; confirm: string }
> = {
    unrecallable: {
        title: "Give up taking this token back?",
        body: "After this you can never recall this token from anyone who holds it, whatever happens. This cannot be undone, by you or by anyone else.",
        confirm: "Give it up for good",
    },
    "policy-locked": {
        title: "Lock this token's policy?",
        body: "After this the policy service that is asked before this token's actions can never be changed or removed, and none can be added if there is none. This cannot be undone, by you or by anyone else.",
        confirm: "Lock it for good",
    },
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
    const removeIcon = usePluginFunctionMutation(tokens2.issuer.removeIcon, {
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
    const [dialog, setDialog] = useState<"mint" | "recall" | null>(null);
    const [confirming, setConfirming] = useState<Permanent | null>(null);
    const [policy, setPolicy] = useState(token.policy);

    const mint = usePluginFunctionMutation(tokens2.issuer.mint, {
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
    const recall = usePluginFunctionMutation(tokens2.issuer.recall, {
        toast: {
            loading: "Recalling",
            success: "Recalled and destroyed",
            error: "Could not recall",
        },
        onSuccess: () => {
            setDialog(null);
            refresh();
        },
    });
    const setFlag = usePluginFunctionMutation(tokens2.issuer.setFlag, {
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
    const setPolicyCall = usePluginFunctionMutation(tokens2.issuer.setPolicy, {
        toast: {
            loading: "Setting the policy",
            success: "Policy set",
            error: "Could not set the policy",
        },
        onSuccess: refresh,
    });

    const issued = toUnits(token.issued, token.precision);
    const most = toUnits(token.maxIssued, token.precision);
    const mintable =
        issued !== null && most !== null && most >= issued
            ? fromUnits(most - issued, token.precision)
            : undefined;
    const policyName = policy.trim();
    const policyOk = policyName === "" || ACCOUNT_PATTERN.test(policyName);

    return (
        <Card>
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
                        <Button
                            size="sm"
                            variant="outline"
                            onClick={() => setDialog("recall")}
                        >
                            Recall
                        </Button>
                    )}
                </div>
            </CardHeader>
            <CardContent className="space-y-6">
                <TokenFacts token={token} />

                <div className="space-y-3">
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor={`untransferable-${token.id}`}>
                                Only I can send it
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                Holders cannot pass it on. You can turn this off
                                again.
                            </p>
                        </div>
                        <Switch
                            id={`untransferable-${token.id}`}
                            checked={token.untransferable}
                            disabled={setFlag.isPending}
                            onCheckedChange={(on) =>
                                setFlag.mutate([token.id, "untransferable", on])
                            }
                        />
                    </div>
                    <div className="flex flex-wrap gap-2">
                        <Button
                            variant="destructive"
                            size="sm"
                            disabled={token.unrecallable}
                            onClick={() => setConfirming("unrecallable")}
                        >
                            {token.unrecallable
                                ? "Can never be recalled"
                                : "Give up recalling, for good"}
                        </Button>
                        <Button
                            variant="destructive"
                            size="sm"
                            disabled={token.policyLocked}
                            onClick={() => setConfirming("policy-locked")}
                        >
                            {token.policyLocked
                                ? "Policy locked for good"
                                : "Lock the policy, for good"}
                        </Button>
                    </div>
                </div>

                <IconUpload token={token} onDone={refresh} />

                <Collapsible>
                    <CollapsibleTrigger className="text-muted-foreground flex items-center gap-1 text-sm">
                        Advanced: policy
                        <ChevronDown className="size-4" />
                    </CollapsibleTrigger>
                    <CollapsibleContent className="space-y-2 pt-3">
                        <p className="text-muted-foreground text-sm">
                            A policy is a service that is asked before this
                            token's actions and can refuse them. The policy
                            itself says which actions it is asked about, and
                            whether it may move holders' balances. Name one only
                            if you know what it does.
                        </p>
                        {token.policyLocked ? (
                            <p className="text-sm">
                                The policy is locked and cannot be changed.
                            </p>
                        ) : (
                            <form
                                className="flex gap-2"
                                onSubmit={(e) => {
                                    e.preventDefault();
                                    if (!policyOk || setPolicyCall.isPending)
                                        return;
                                    setPolicyCall.mutate([
                                        token.id,
                                        policyName,
                                    ]);
                                }}
                            >
                                <Input
                                    aria-label="Policy service"
                                    value={policy}
                                    onChange={(e) => setPolicy(e.target.value)}
                                    placeholder="Service account (empty for none)"
                                    autoComplete="off"
                                    autoCapitalize="none"
                                    spellCheck={false}
                                />
                                <Button
                                    type="submit"
                                    variant="outline"
                                    disabled={
                                        !policyOk ||
                                        policyName === token.policy ||
                                        setPolicyCall.isPending
                                    }
                                >
                                    {policyName === ""
                                        ? "Remove policy"
                                        : "Set policy"}
                                </Button>
                            </form>
                        )}
                    </CollapsibleContent>
                </Collapsible>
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
                open={dialog === "recall"}
                onOpenChange={(open) => !open && setDialog(null)}
                title={`Recall ${tokenName(token.id)}`}
                description="This takes tokens out of a holder's balance and destroys them. The holder sees that you did it."
                precision={token.precision}
                accountLabel="From account"
                askMemo
                confirmLabel="Recall and destroy"
                destructive
                pending={recall.isPending}
                onSubmit={({ amount, account, memo }) =>
                    recall.mutate([token.id, account, amount, memo])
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
        <PageContainer className="max-w-2xl space-y-6">
            <CreateToken user={user} />

            <div className="space-y-4">
                <h2 className="text-lg font-semibold">Tokens you own</h2>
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
                ) : owned.data.length === 0 ? (
                    <p className="text-muted-foreground text-sm">
                        You do not own any tokens. Create one above. If you just
                        created one and it is not listed, accept its ownership
                        below.
                    </p>
                ) : (
                    owned.data.map((token) => (
                        <OwnedToken key={token.id} token={token} user={user} />
                    ))
                )}
            </div>

            <AcceptOwnership user={user} />
        </PageContainer>
    );
};
