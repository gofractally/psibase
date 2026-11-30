import { useState } from "react";
import { useLocation, useNavigate, useSearchParams } from "react-router-dom";

import { MemoField, memoTooLong } from "@/components/memo-field";
import { TokenSelect } from "@/components/token-select";

import { useFoundToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { formatAmount, isZero, normalizeAmount, toUnits } from "@/lib/decimal";
import { parseRequest } from "@/lib/request-link";
import { ACCOUNT_PATTERN, spendable, tokenName, tokenOf } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";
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
import { Switch } from "@shared/shadcn/ui/switch";

/** A token chosen with a button on another page of this app. */
const tokenFromState = (state: unknown): number | undefined =>
    typeof state === "object" &&
    state !== null &&
    "token" in state &&
    typeof state.token === "number"
        ? state.token
        : undefined;

export const Send = () => {
    const { user, wallet } = useWallet();
    const navigate = useNavigate();
    const location = useLocation();
    const [searchParams] = useSearchParams();

    // What a payment-request link asked for, read once. The form below
    // shows all of it, and nothing is sent until the user presses Send.
    const [request] = useState(() => parseRequest(searchParams));
    const fromLink = Object.keys(request).length > 0;

    // The tokens the user has some of: nothing else can be sent.
    const mine = spendable(wallet);
    const [chosen, setTokenId] = useState<number | undefined>(
        () =>
            request.token ??
            tokenFromState(location.state) ??
            (mine.length === 1 && !request.symbol
                ? mine[0].tokenId
                : undefined),
    );
    // A link written by hand may name the token by its symbol.
    const named = useFoundToken(request.symbol ?? "");
    const tokenId = chosen ?? named.data?.id;
    const [to, setTo] = useState(request.to ?? "");
    const [amount, setAmount] = useState(request.amount ?? "");
    const [memo, setMemo] = useState(request.memo ?? "");
    const [requireAck, setRequireAck] = useState(false);

    const send = usePluginFunctionMutation(tokens2.transfer.send, {
        toast: {
            loading: "Sending",
            success: "Sent",
            error: "Could not send",
        },
        // The wallet is not refetched: the transfer's events update it.
        onSuccess: () => navigate("/"),
    });

    const balance = mine.find((b) => b.tokenId === tokenId)?.amount;
    const precision =
        tokenId === undefined ? undefined : tokenOf(wallet, tokenId)?.precision;
    const holds = balance !== undefined && precision !== undefined;

    const recipient = to.trim();
    let toError: string | null = null;
    if (recipient !== "") {
        if (!ACCOUNT_PATTERN.test(recipient)) {
            toError = "That is not an account name.";
        } else if (recipient === user) {
            toError = "That is your own account.";
        }
    }

    const normalized = holds ? normalizeAmount(amount, precision) : null;
    let amountError: string | null = null;
    if (holds && amount.trim() !== "") {
        if (normalized === null) {
            amountError =
                precision === 0
                    ? "Enter a whole number."
                    : `Enter a number with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            amountError = "Enter more than zero.";
        } else if (
            (toUnits(normalized, precision) ?? 0n) >
            (toUnits(balance, precision) ?? 0n)
        ) {
            amountError = `You have ${formatAmount(balance)}.`;
        }
    }

    const ready =
        tokenId !== undefined &&
        normalized !== null &&
        amountError === null &&
        recipient !== "" &&
        toError === null &&
        !memoTooLong(memo);

    return (
        <PageContainer className="max-w-xl space-y-4">
            {fromLink && (
                <Alert>
                    <AlertTitle>This is a payment request</AlertTitle>
                    <AlertDescription>
                        The link you opened filled in this form. Check who it
                        pays and how much before you send.
                    </AlertDescription>
                </Alert>
            )}
            <Card>
                <CardHeader>
                    <CardTitle>Send</CardTitle>
                    <CardDescription>
                        They may need to accept it. Until they do, you can take
                        it back.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    {mine.length === 0 ? (
                        <p className="text-muted-foreground text-sm">
                            You have no tokens to send yet.
                        </p>
                    ) : (
                        <form
                            className="space-y-4"
                            onSubmit={(e) => {
                                e.preventDefault();
                                if (!ready || send.isPending) return;
                                if (
                                    tokenId === undefined ||
                                    normalized === null
                                )
                                    return;
                                send.mutate([
                                    tokenId,
                                    recipient,
                                    normalized,
                                    memo,
                                    requireAck,
                                ]);
                            }}
                        >
                            <div className="space-y-1.5">
                                <Label htmlFor="send-token">Token</Label>
                                <TokenSelect
                                    id="send-token"
                                    wallet={wallet}
                                    balances={mine}
                                    value={holds ? tokenId : undefined}
                                    onChange={setTokenId}
                                />
                                {tokenId !== undefined && !holds && (
                                    <p className="text-destructive text-sm">
                                        You have no {tokenName(tokenId)}. Choose
                                        a token you hold.
                                    </p>
                                )}
                            </div>
                            <div className="space-y-1.5">
                                <Label htmlFor="send-to">To</Label>
                                <Input
                                    id="send-to"
                                    value={to}
                                    onChange={(e) => setTo(e.target.value)}
                                    placeholder="Account name"
                                    autoComplete="off"
                                    autoCapitalize="none"
                                    spellCheck={false}
                                />
                                {toError && (
                                    <p className="text-destructive text-sm">
                                        {toError}
                                    </p>
                                )}
                            </div>
                            <div className="space-y-1.5">
                                <div className="flex items-baseline justify-between">
                                    <Label htmlFor="send-amount">Amount</Label>
                                    {holds && (
                                        <span className="text-muted-foreground text-xs">
                                            You have {formatAmount(balance)}
                                        </span>
                                    )}
                                </div>
                                <div className="flex gap-2">
                                    <Input
                                        id="send-amount"
                                        value={amount}
                                        onChange={(e) =>
                                            setAmount(e.target.value)
                                        }
                                        inputMode="decimal"
                                        autoComplete="off"
                                        placeholder="0"
                                    />
                                    <Button
                                        type="button"
                                        variant="outline"
                                        disabled={!holds}
                                        onClick={() =>
                                            holds && setAmount(balance)
                                        }
                                    >
                                        Max
                                    </Button>
                                </div>
                                {amountError && (
                                    <p className="text-destructive text-sm">
                                        {amountError}
                                    </p>
                                )}
                            </div>
                            <MemoField
                                id="send-memo"
                                value={memo}
                                onChange={setMemo}
                            />
                            <div className="flex items-start justify-between gap-4">
                                <div className="space-y-1">
                                    <Label htmlFor="send-require-ack">
                                        Wait for them to accept it
                                    </Label>
                                    <p className="text-muted-foreground text-sm">
                                        Even if they accept this token
                                        automatically, this transfer waits
                                        until they accept it. Until then you
                                        can take it back.
                                    </p>
                                </div>
                                <Switch
                                    id="send-require-ack"
                                    checked={requireAck}
                                    onCheckedChange={setRequireAck}
                                />
                            </div>
                            <Button
                                type="submit"
                                className="w-full"
                                disabled={!ready || send.isPending}
                            >
                                Send
                            </Button>
                        </form>
                    )}
                </CardContent>
            </Card>
        </PageContainer>
    );
};
