import { useState } from "react";
import {
    Link,
    useLocation,
    useNavigate,
    useSearchParams,
} from "react-router-dom";

import { MemoField, memoTooLong } from "@/components/memo-field";
import { FormScreen } from "@/components/screen";
import { TokenSelect } from "@/components/token-select";

import { useCommand } from "@/hooks/use-command";
import { useIssuerKept } from "@/hooks/use-issuer-kept";
import { useFoundToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { commands } from "@/lib/commands";
import {
    formatAmount,
    isZero,
    normalizeAmount,
    notAnAmount,
    toUnits,
} from "@/lib/decimal";
import { balancesKeptByIssuer } from "@/lib/issuer";
import { parseRequest } from "@/lib/request-link";
import {
    ACCOUNT_PATTERN,
    spendable,
    tokenName,
    tokenOf,
    waitingToClaim,
} from "@/lib/wallet";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";
import { Button } from "@shared/shadcn/ui/button";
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

    const send = useCommand(commands.send, {
        toast: {
            loading: "Sending",
            success: "Sent",
            error: "Could not send",
        },
        // The wallet is not refetched: the transfer's events update it.
        // To the token's own screen, where what was sent shows: landed,
        // in its history, or waiting, where it can be taken back.
        onSuccess: (_, [sent]) => navigate(`/token/${sent}`),
    });

    // A token whose balances its issuer keeps is in none of the wallet's
    // lists: what the user has of it is what the issuer's contract
    // answers for the user's own address.
    const kept = useIssuerKept(
        user,
        mine.some((b) => b.tokenId === tokenId) ? undefined : tokenId,
    ).find(
        (k) => k.token.id === tokenId && balancesKeptByIssuer(k.token),
    );
    const balance =
        mine.find((b) => b.tokenId === tokenId)?.amount ?? kept?.amount;
    const precision =
        tokenId === undefined
            ? undefined
            : (tokenOf(wallet, tokenId)?.precision ?? kept?.token.precision);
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
            amountError = notAnAmount(amount, precision);
        } else if (isZero(normalized)) {
            amountError = "Enter more than zero.";
        } else if (
            (toUnits(normalized, precision) ?? 0n) >
            (toUnits(balance, precision) ?? 0n)
        ) {
            amountError = `You have ${formatAmount(balance)}.`;
        }
    }

    const unclaimed = [
        ...new Set(
            wallet.pending
                .filter((p) => p.debitor === user)
                .map((p) => p.tokenId),
        ),
    ].flatMap((id) => {
        const line = waitingToClaim(wallet, user, id);
        return line ? [{ tokenId: id, line }] : [];
    });

    const ready =
        tokenId !== undefined &&
        normalized !== null &&
        amountError === null &&
        recipient !== "" &&
        toError === null &&
        !memoTooLong(memo);

    return (
        <FormScreen
            title="Send"
            lede="They may need to accept it. Until they do, you can take it back."
        >
            {fromLink && (
                <Alert>
                    <AlertTitle>This is a payment request</AlertTitle>
                    <AlertDescription>
                        The link you opened filled in this form. Check who it
                        pays and how much before you send.
                    </AlertDescription>
                </Alert>
            )}
            {mine.length === 0 && !kept ? (
                <div className="text-muted-foreground space-y-1 text-sm">
                    <p>You have no tokens to send yet.</p>
                    {/* What waits of a token not accepted yet (a new
                        account's welcome payment): not the user's to
                        send until they accept the token and claim it,
                        on the token's screen. */}
                    {unclaimed.map(({ tokenId, line }) => (
                        <p key={tokenId} data-testid="send-waiting-to-claim">
                            <Link
                                to={`/token/${tokenId}`}
                                className="underline underline-offset-2"
                            >
                                {tokenName(tokenId)}
                            </Link>
                            : {line}.
                        </p>
                    ))}
                </div>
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
                                {kept && tokenId !== undefined && (
                                    <p
                                        className="text-sm"
                                        data-testid="send-issuer-kept"
                                    >
                                        {tokenName(tokenId)}: you have{" "}
                                        {formatAmount(kept.amount ?? "0")},
                                        as its issuer's contract answers
                                        (balances kept by its issuer).
                                    </p>
                                )}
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
                                className="w-full rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                                disabled={!ready || send.isPending}
                            >
                                Send
                            </Button>
                        </form>
            )}
        </FormScreen>
    );
};
