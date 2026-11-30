import { useState } from "react";
import { useLocation } from "react-router-dom";

import { MemoField, memoTooLong } from "@/components/memo-field";
import { TokenSelect } from "@/components/token-select";

import { useFoundToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { isZero, normalizeAmount } from "@/lib/decimal";
import { buildRequestLink } from "@/lib/request-link";
import {
    TOKEN_NAME_PATTERN,
    listedBalances,
    tokenName,
    tokenOf,
} from "@/lib/wallet";

import { CopyButton } from "@shared/components/copy-button";
import { PageContainer } from "@shared/components/page-container";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

export const Receive = () => {
    const { user, wallet } = useWallet();
    const location = useLocation();
    const preset =
        typeof location.state?.token === "number"
            ? (location.state.token as number)
            : undefined;

    // The list offers the user's own tokens. One chosen on another page
    // that is not among them (the user has none of it yet) is named in
    // the field below instead, by its number.
    const listed =
        preset !== undefined &&
        listedBalances(wallet).some((b) => b.tokenId === preset);
    const [tokenId, setTokenId] = useState<number | undefined>(
        listed ? preset : undefined,
    );
    // A token the user does not hold yet is named by its symbol or its
    // number, and looked up: the link carries the number.
    const [otherToken, setOtherToken] = useState(
        preset !== undefined && !listed ? `#${preset}` : "",
    );
    const other = otherToken.trim();
    const found = useFoundToken(tokenId === undefined ? other : "");
    const otherOk = other === "" || TOKEN_NAME_PATTERN.test(other);
    const [amount, setAmount] = useState("");
    const [memo, setMemo] = useState("");

    const token = tokenId ?? (otherOk ? found.data?.id : undefined);
    const precision =
        token === undefined
            ? undefined
            : (tokenOf(wallet, token)?.precision ?? found.data?.precision);
    const otherError =
        tokenId !== undefined || other === ""
            ? null
            : !otherOk
              ? "Enter a token's symbol or its number."
              : found.isError
                ? "That token could not be looked up."
                : found.data === null
                  ? "There is no such token."
                  : null;
    const looking =
        tokenId === undefined && other !== "" && otherOk && found.isPending;

    // With a token whose decimal places are known, the amount is written
    // as that token writes it; otherwise it goes as typed, and the payer's
    // wallet checks it.
    const typed = amount.trim();
    let linkAmount: string | undefined;
    let amountError: string | null = null;
    if (typed !== "") {
        const normalized =
            precision === undefined
                ? /^\d{1,20}(\.\d{1,18})?$/.test(typed)
                    ? typed
                    : null
                : normalizeAmount(typed, precision);
        if (normalized === null) {
            amountError =
                precision === undefined
                    ? "Enter a number."
                    : precision === 0
                      ? "Enter a whole number."
                      : `Enter a number with at most ${precision} decimal places.`;
        } else if (isZero(normalized)) {
            amountError = "Enter more than zero.";
        } else {
            linkAmount = normalized;
        }
    }

    const valid =
        amountError === null &&
        otherError === null &&
        !looking &&
        !memoTooLong(memo);
    const link = buildRequestLink(window.location.origin, {
        to: user,
        token,
        amount: linkAmount,
        memo: memo || undefined,
    });

    return (
        <PageContainer className="max-w-xl space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle>Your account name</CardTitle>
                    <CardDescription>
                        Anyone who knows it can send you tokens.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="bg-muted/40 flex items-center justify-between rounded-md border px-3 py-2">
                        <span className="font-mono text-lg">{user}</span>
                        <CopyButton
                            text={user}
                            ariaLabel="Copy your account name"
                        />
                    </div>
                    <p className="text-muted-foreground mt-3 text-sm">
                        What you are sent waits on your Balances page until you
                        accept it, unless you have chosen, on that token's
                        page, to accept the token automatically.
                    </p>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>Request a payment</CardTitle>
                    <CardDescription>
                        Make a link that opens the payer's wallet with the
                        transfer filled in. Everything you enter here is in the
                        link, readable by whoever you share it with.
                    </CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="request-token">Token</Label>
                        <TokenSelect
                            id="request-token"
                            wallet={wallet}
                            value={tokenId}
                            onChange={setTokenId}
                            noneLabel="Another token, or let them choose"
                        />
                        {tokenId === undefined && (
                            <Input
                                aria-label="Token symbol or number"
                                value={otherToken}
                                onChange={(e) => setOtherToken(e.target.value)}
                                placeholder="Token symbol or number (optional)"
                                autoComplete="off"
                                autoCapitalize="none"
                                spellCheck={false}
                            />
                        )}
                        {otherError && (
                            <p className="text-destructive text-sm">
                                {otherError}
                            </p>
                        )}
                        {tokenId === undefined && found.data && otherOk && (
                            <p
                                className="text-muted-foreground text-sm"
                                data-testid="request-token-found"
                            >
                                {tokenName(found.data.id)}
                                {found.data.symbol
                                    ? `, token #${found.data.id}`
                                    : ""}
                            </p>
                        )}
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="request-amount">
                            Amount (optional)
                        </Label>
                        <Input
                            id="request-amount"
                            value={amount}
                            onChange={(e) => setAmount(e.target.value)}
                            inputMode="decimal"
                            autoComplete="off"
                            placeholder="0"
                        />
                        {amountError && (
                            <p className="text-destructive text-sm">
                                {amountError}
                            </p>
                        )}
                    </div>
                    <MemoField
                        id="request-memo"
                        value={memo}
                        onChange={setMemo}
                    />
                    <div className="space-y-1.5">
                        <Label htmlFor="request-link">Link to share</Label>
                        {valid ? (
                            <div className="flex items-center gap-2">
                                <Input
                                    id="request-link"
                                    readOnly
                                    value={link}
                                    onFocus={(e) => e.target.select()}
                                    className="font-mono text-xs"
                                />
                                <CopyButton
                                    text={link}
                                    ariaLabel="Copy the payment link"
                                />
                            </div>
                        ) : (
                            <p className="text-muted-foreground text-sm">
                                Fix the fields above to get a link.
                            </p>
                        )}
                    </div>
                </CardContent>
            </Card>
        </PageContainer>
    );
};
